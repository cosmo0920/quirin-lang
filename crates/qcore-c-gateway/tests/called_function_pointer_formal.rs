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

//! Card **CG10-CALLED-FUNCTION-POINTER-FORMALS**: Clang end-to-end tests for
//! fail-closed lowering of direct calls through a function-pointer formal
//! `R (*f)(A)` (`f(...)` and `(*f)(...)`).
//!
//! Every fixture is target-portable C (LLP64-safe: no `long`, no host header).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(void);
void q_free(void *p);
void my_free(void *p);
void fallback_cb(int x);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "q_base.qv".to_owned(),
        include_str!("fixtures/contracts/q_base.qv").to_owned(),
    )]))
    .expect("the fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent CG10-CALLED-FUNCTION-POINTER-FORMALS test: {reason}"
            );
            false
        }
    }
}

fn run_function(source: &str, function: &str) -> (AnalysisStatus, Vec<String>) {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        function,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get(function))
        .unwrap_or_else(|| panic!("`{function}` projected: {outcome:?}"));
    verdict_lock::record_running_case(
        &format!("// function: {function}\n{text}"),
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    );
    (
        result.status,
        result
            .diagnostics
            .iter()
            .map(|diagnostic| match &diagnostic.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    )
}

fn run(source: &str) -> (AnalysisStatus, Vec<String>) {
    run_function(source, "subject")
}

fn assert_safe(source: &str) {
    let (status, descriptions) = run(source);
    assert_eq!(status, AnalysisStatus::Safe, "{source}\n{descriptions:?}");
}

fn assert_unknown_with(source: &str, wanted_substring: &str) {
    let (status, descriptions) = run(source);
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "{source}\n{descriptions:?}"
    );
    assert!(
        descriptions.iter().any(|d| d.contains(wanted_substring)),
        "{source}\nwanted substring {wanted_substring:?} in {descriptions:?}"
    );
}

// ---- positive controls ------------------------------------------------

#[test]
fn null_guarded_direct_and_dereferenced_fp_formal_calls_are_safe() {
    if !clang_available() {
        return;
    }
    // Direct spelling f(x) under `if (cb)`.
    assert_safe("void subject(int x, void (*cb)(int)) { if (cb) { cb(x); } }");
    // Dereferenced spelling (*f)(x) under `if (cb)`.
    assert_safe("void subject(int x, void (*cb)(int)) { if (cb) { (*cb)(x); } }");
    // Early-return null guard + return-position call `return cb(x);`.
    assert_safe("int subject(int x, int (*cb)(int)) { if (!cb) { return -1; } return cb(x); }");
    // Early-return null guard + return-position dereferenced call `return (*cb)(x);`.
    assert_safe(
        "int subject(int x, int (*cb)(int)) { if (cb == 0) { return -1; } return (*cb)(x); }",
    );
    // Assignment from callback formal into a scalar local.
    assert_safe(
        "int subject(int x, int (*cb)(int)) { int r = 0; if (cb != 0) { r = cb(x); } return r; }",
    );
    // Declaration initializer from dereferenced callback formal.
    assert_safe(
        "int subject(int x, int (*cb)(int)) { if (cb) { int r = (*cb)(x); return r; } return 0; }",
    );
    // Local allocation not passed to callback and properly freed afterwards.
    assert_safe(
        "void subject(int x, void (*cb)(int)) { void *p = q_alloc(); if (cb) { cb(x); } q_free(p); }",
    );
}

// ---- local leak soundness control -------------------------------------

#[test]
fn local_leak_alongside_called_fp_formal_is_detected_as_unsafe() {
    if !clang_available() {
        return;
    }
    let (status, descriptions) =
        run("void subject(int x, void (*cb)(int)) { void *p = q_alloc(); if (cb) { cb(x); } }");
    assert_eq!(
        status,
        AnalysisStatus::Unsafe,
        "local leak must stay Unsafe, got {status:?}: {descriptions:?}"
    );
    assert!(
        descriptions.iter().any(|d| d.contains("Leak")),
        "expected Leak diagnostic, got {descriptions:?}"
    );
}

// ---- fail-closed negative controls ------------------------------------

#[test]
fn unguarded_nullable_fp_formal_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Direct spelling without null check.
    assert_unknown_with(
        "void subject(int x, void (*cb)(int)) { cb(x); }",
        "unguarded nullable function-pointer formal `cb`",
    );
    // Dereferenced spelling without null check.
    assert_unknown_with(
        "void subject(int x, void (*cb)(int)) { (*cb)(x); }",
        "unguarded nullable function-pointer formal `cb`",
    );
    // Return position without null check.
    assert_unknown_with(
        "int subject(int x, int (*cb)(int)) { return cb(x); }",
        "unguarded nullable function-pointer formal `cb`",
    );
    // Guarded on only one branch of a join: still possibly null after join.
    assert_unknown_with(
        "void subject(int cond, int x, void (*cb)(int)) \
         { if (cond) { if (!cb) { return; } } cb(x); }",
        "unguarded nullable function-pointer formal `cb`",
    );
}

#[test]
fn rebound_and_volatile_fp_formals_stay_unknown() {
    if !clang_available() {
        return;
    }
    // Rebound formal, even when null-guarded before the call.
    assert_unknown_with(
        "void subject(int x, void (*cb)(int)) { cb = fallback_cb; if (cb) { cb(x); } }",
        "rebound function-pointer formal `cb`",
    );
    // Volatile-qualified formal `void (* volatile cb)(int)`.
    assert_unknown_with(
        "void subject(int x, void (* volatile cb)(int)) { if (cb) { cb(x); } }",
        "volatile function-pointer formal `cb`",
    );
}

#[test]
fn tracked_allocation_passed_to_unknown_callback_stays_unknown() {
    if !clang_available() {
        return;
    }
    // Passing a live local allocation to an unknown callback, then freeing it.
    assert_unknown_with(
        "void subject(void (*cb)(void *)) \
         { void *p = q_alloc(); if (cb) { cb(p); } q_free(p); }",
        "tracked pointer `p` passed to unknown callback formal `cb`",
    );
    // Passing a live local allocation to an unknown callback without freeing it:
    // refuses the callback call AND catches the local leak (never Safe).
    let (status, descriptions) = run("void subject(void (*cb)(void *)) \
         { void *p = q_alloc(); if (cb) { cb(p); } }");
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "got {status:?}: {descriptions:?}"
    );
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("tracked pointer `p` passed to unknown callback formal `cb`")),
        "got {descriptions:?}"
    );
    // Passing the address of a local pointer to an unknown callback.
    assert_unknown_with(
        "void subject(void (*cb)(void **)) \
         { void *p = q_alloc(); if (cb) { cb(&p); } q_free(p); }",
        "unmodeled argument expression",
    );
    // A formal named like a contracted function (`q_free`) is NEVER resolved to `q_free`.
    let (status, descriptions) = run("void subject(void (*q_free)(void *)) \
         { void *p = q_alloc(); if (q_free) { q_free(p); } }");
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "got {status:?}: {descriptions:?}"
    );
    assert!(
        descriptions
            .iter()
            .any(|d| d.contains("tracked pointer `p` passed to unknown callback formal `q_free`")),
        "got {descriptions:?}"
    );
}

#[test]
fn plain_summary_publication_stays_withheld_for_called_fp_formal_body() {
    if !clang_available() {
        return;
    }
    // Even when `apply` itself is null-guarded, no plain Borrowed-only summary
    // is published for it: callers passing a tracked allocation stay Unknown.
    assert_unknown_with(
        "void apply(void *p, void (*free_cb)(void *)) { if (free_cb) { free_cb(p); } } \
         void subject(void) { void *t = q_alloc(); apply(t, my_free); q_free(t); }",
        "call to uncontracted function `apply`",
    );
}

/// Every case above, replayed and pinned by
/// `locks/called_function_pointer_formal.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "called_function_pointer_formal",
        "subject",
        "called_function_pointer_formal",
        &verdict_lock::canonical_contracts_sha256(&[(
            "q_base.qv",
            include_str!("fixtures/contracts/q_base.qv"),
        )]),
        &[
            (
                "null_guarded_direct_and_dereferenced_fp_formal_calls_are_safe",
                null_guarded_direct_and_dereferenced_fp_formal_calls_are_safe as fn(),
            ),
            (
                "local_leak_alongside_called_fp_formal_is_detected_as_unsafe",
                local_leak_alongside_called_fp_formal_is_detected_as_unsafe as fn(),
            ),
            (
                "unguarded_nullable_fp_formal_stays_unknown",
                unguarded_nullable_fp_formal_stays_unknown as fn(),
            ),
            (
                "rebound_and_volatile_fp_formals_stay_unknown",
                rebound_and_volatile_fp_formals_stay_unknown as fn(),
            ),
            (
                "tracked_allocation_passed_to_unknown_callback_stays_unknown",
                tracked_allocation_passed_to_unknown_callback_stays_unknown as fn(),
            ),
            (
                "plain_summary_publication_stays_withheld_for_called_fp_formal_body",
                plain_summary_publication_stays_withheld_for_called_fp_formal_body as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/called_function_pointer_formal.verdicts.lock"
    ));
}
