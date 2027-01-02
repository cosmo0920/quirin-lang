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

//! Card `W43-COLLECTION-CONTRACT-VOCABULARY`:
//! resource contract vocabulary v1 (`resource_contract_v1`) has no contract or
//! summary clause for "an owned array of owned elements". Destroy helpers over
//! a caller's `void **items` array and builders returning a filled collection
//! must stay fail-closed (non-`Safe`), and freeing an outer array without
//! freeing its stored owned elements must stay non-`Safe`, while flat single
//! owned pointer acquisition and release via contracted `q_alloc`/`q_free`
//! certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Destroying a caller's `void **items` array of owned allocations via a
//!      counted loop freeing each `items[i]` then `q_free(items)` stays
//!      `Unknown` (non-`Safe`).
//!   2. Calling a same-TU uncontracted destroy helper `destroy_items(items, n)`
//!      (freeing each `items[i]` in a loop then `q_free(items)`) stays
//!      `Unknown` (non-`Safe`).
//!   3. Calling a same-TU element-only destroy helper `destroy_elements(items, n)`
//!      (freeing each `items[i]` in a loop without freeing `items`, whose plain
//!      summary publication is withheld) followed by `q_free(items)` stays
//!      `Unknown` (non-`Safe`).
//!   4. Calling an external uncontracted destroy helper `ext_destroy_items(items, n)`
//!      stays `Unknown` (non-`Safe`).
//!   5. Calling a same-TU builder `make_items()` returning a filled `void **items`
//!      collection (whose return observation degrades to `Ambiguous`, publishing
//!      no summary) and freeing `items` stays `Unknown` (non-`Safe`).
//!   6. Freeing the outer `void **items` array via `q_free(items)` without
//!      freeing stored owned elements (single slot `items[0]` and counted-loop
//!      `items[i]`) stays non-`Safe` (`Unsafe` with a `Leak` diagnostic).
//! - Positive controls:
//!   7. Flat single owned pointer acquired via contracted `q_alloc` and
//!   released via contracted `q_free` certifies `Safe` with certificate
//!   recheck.
//!   8. Flat single owned pointer acquired via contracted `q_alloc` and
//!   released via a same-TU flat release wrapper `release_flat` certifies
//!   `Safe` with certificate recheck.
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
void *q_alloc(size_t n);
void q_free(void *p);
void ext_destroy_items(void **items, size_t n);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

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
        "collection_contract_vocabulary.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent collection-contract-vocabulary test: {reason}");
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
// Negative fail-closed controls: collection destroy helpers, filled-collection
// builders, and outer-array-only release stay non-Safe
// ---------------------------------------------------------------------------

#[test]
fn destroying_formal_array_of_owned_elements_via_loop_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void **items, size_t n) {
    size_t i;
    for (i = 0; i < n; i++) {
        q_free(items[i]);
    }
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "destroying a caller's `void **items` via loop then `q_free(items)` must stay Unknown: {run:?}"
    );
    assert!(
        !run.diagnostics.is_empty(),
        "refused destroy loop over formal `void **items` must retain refusal diagnostics: {run:?}"
    );
}

#[test]
fn caller_invoking_same_tu_destroy_helper_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static void destroy_items(void **items, size_t n) {
    size_t i;
    for (i = 0; i < n; i++) {
        q_free(items[i]);
    }
    q_free(items);
}

void subject(size_t n) {
    void **items = q_alloc(n * 8);
    size_t i;
    for (i = 0; i < n; i++) {
        items[i] = q_alloc(8);
    }
    destroy_items(items, n);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "calling same-TU uncontracted `destroy_items` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_call("destroy_items"),
        "caller must see `destroy_items` as uncontracted (no summary published): {run:?}"
    );
}

#[test]
fn caller_invoking_element_only_destroy_helper_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static void destroy_elements(void **items, size_t n) {
    size_t i;
    for (i = 0; i < n; i++) {
        q_free(items[i]);
    }
}

void subject(size_t n) {
    void **items = q_alloc(n * 8);
    size_t i;
    for (i = 0; i < n; i++) {
        items[i] = q_alloc(8);
    }
    destroy_elements(items, n);
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "calling same-TU element-only `destroy_elements` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_call("destroy_elements"),
        "summary publication must be withheld for `destroy_elements`: {run:?}"
    );
}

#[test]
fn caller_invoking_external_uncontracted_destroy_helper_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n) {
    void **items = q_alloc(n * 8);
    size_t i;
    for (i = 0; i < n; i++) {
        items[i] = q_alloc(8);
    }
    ext_destroy_items(items, n);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "calling external uncontracted `ext_destroy_items` must stay Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_call("ext_destroy_items"),
        "caller must record uncontracted call to `ext_destroy_items`: {run:?}"
    );
}

#[test]
fn caller_invoking_builder_returning_filled_collection_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "\
static void **make_items(void) {
    void **items = q_alloc(16);
    items[0] = q_alloc(8);
    return items;
}

void subject(void) {
    void **items = make_items();
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "a builder returning a filled collection must publish no summary, keeping caller Unknown: {run:?}"
    );
    assert!(
        run.has_uncontracted_call("make_items"),
        "caller must see `make_items` as uncontracted: {run:?}"
    );
}

#[test]
fn freeing_outer_array_without_freeing_single_stored_element_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    void **items = q_alloc(16);
    items[0] = q_alloc(8);
    q_free(items);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "freeing outer `void **items` without freeing `items[0]` must stay non-Safe (Unsafe): {run:?}"
    );
    assert!(
        run.has_leak(),
        "freeing outer `void **items` without freeing `items[0]` must report a Leak: {run:?}"
    );
}

#[test]
fn freeing_outer_array_without_freeing_loop_stored_elements_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(size_t n) {
    void **items = q_alloc(n * 8);
    size_t i;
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
        "freeing outer `void **items` without freeing loop-stored elements must stay non-Safe (Unsafe): {run:?}"
    );
    assert!(
        run.has_leak(),
        "freeing outer `void **items` without freeing loop-stored elements must report a Leak: {run:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: flat single owned pointer acquired and released via
// contracted `q_alloc`/`q_free` certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn flat_single_owned_pointer_acquire_and_release_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(void) {
    void *p = q_alloc(16);
    q_free(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "flat single owned pointer acquired via `q_alloc` and released via `q_free` must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "Safe flat single-resource lifecycle must emit no diagnostics: {run:?}"
    );
}

#[test]
fn flat_single_owned_pointer_released_via_flat_wrapper_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
static void release_flat(void *p) {
    q_free(p);
}

void subject(void) {
    void *p = q_alloc(16);
    release_flat(p);
}
";
    let run = run_subject(source);
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "flat single owned pointer released via a flat single-resource wrapper must certify Safe: {run:?}"
    );
    assert!(
        run.diagnostics.is_empty(),
        "Safe flat wrapper lifecycle must emit no diagnostics: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/collection_contract_vocabulary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "collection_contract_vocabulary",
        "subject",
        "collection_contract_vocabulary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "collection_contract_vocabulary.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "destroying_formal_array_of_owned_elements_via_loop_stays_unknown",
                destroying_formal_array_of_owned_elements_via_loop_stays_unknown as fn(),
            ),
            (
                "caller_invoking_same_tu_destroy_helper_stays_unknown",
                caller_invoking_same_tu_destroy_helper_stays_unknown as fn(),
            ),
            (
                "caller_invoking_element_only_destroy_helper_stays_unknown",
                caller_invoking_element_only_destroy_helper_stays_unknown as fn(),
            ),
            (
                "caller_invoking_external_uncontracted_destroy_helper_stays_unknown",
                caller_invoking_external_uncontracted_destroy_helper_stays_unknown as fn(),
            ),
            (
                "caller_invoking_builder_returning_filled_collection_stays_unknown",
                caller_invoking_builder_returning_filled_collection_stays_unknown as fn(),
            ),
            (
                "freeing_outer_array_without_freeing_single_stored_element_stays_non_safe",
                freeing_outer_array_without_freeing_single_stored_element_stays_non_safe as fn(),
            ),
            (
                "freeing_outer_array_without_freeing_loop_stored_elements_stays_non_safe",
                freeing_outer_array_without_freeing_loop_stored_elements_stays_non_safe as fn(),
            ),
            (
                "flat_single_owned_pointer_acquire_and_release_certifies_safe",
                flat_single_owned_pointer_acquire_and_release_certifies_safe as fn(),
            ),
            (
                "flat_single_owned_pointer_released_via_flat_wrapper_certifies_safe",
                flat_single_owned_pointer_released_via_flat_wrapper_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/collection_contract_vocabulary.verdicts.lock"
    ));
}
