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

//! Card W47-ARENA-INTERIOR-READING conformance tests.
//!
//! Verifies the fail-closed interior-reading custody and nullness boundary for
//! `resource_return_interior(arena, nullable)` (as used by `cfl_arena_calloc`),
//! matching `QCore.ArenaInteriorReading`:
//!
//! - Negative fail-closed controls:
//!   1. Freeing the interior pointer directly with `q_free(p)` (with or without
//!      a NULL check) is `Unsafe` (`InvalidRelease`).
//!   2. Using or dereferencing `p` after `arena_destroy(a)` is `Unsafe`
//!      (`UseAfterRelease`).
//!   3. Dereferencing `p` without a NULL check when nullable stays non-`Safe`
//!      (fail-closed `Unknown`).
//!   4. Leaking `a` without calling `arena_destroy(a)` is `Unsafe` (`Leak`).
//!   5. Allocating from an already-destroyed arena stays non-`Safe`.
//! - Positive controls:
//!   6. NULL-checking `p`, dereferencing and using it while `a` is live, and
//!   calling `arena_destroy(a)` cleanly certifies `Safe` with certificate
//!   recheck.
//!   7. Allocating multiple interior blocks from the same live arena,
//!   NULL-checking and dereferencing each while `a` is live, and calling
//!   `arena_destroy(a)` certifies `Safe` (C04.3.1 arena distinction).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, no hosted headers). Contracts are synthetic
//! trusted test assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
#define NULL ((void *)0)
struct cfl_arena {
    unsigned int capacity;
    unsigned int used;
};
struct cfl_arena *arena_create(void);
void arena_destroy(struct cfl_arena *arena);
void *cfl_arena_calloc(struct cfl_arena *arena, size_t count, size_t size);
void q_free(void *p);
int use_item(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn arena_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn arena_destroy(arena: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(arena, nullable);
    ensures normal resource_return_none();
};

extern fn cfl_arena_calloc(arena: ptr<mut, u8>, count: usize, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_borrowed(count);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_interior(arena, nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn use_item(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "invalid explicit Clang: {reason}"
            );
            eprintln!("skipping Clang-dependent arena interior reading test: {reason}");
            false
        }
    }
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "arena_interior_reading.qv".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]))
    .expect("arena interior reading test contracts must load cleanly")
}

fn analyze(body: &str) -> (UnrestrictedLegacyResult, LegacyFunctionSummary) {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .expect("fixture must parse and analyze");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            panic!("expected partial summary for test fixture")
        }
    };
    let summary = program
        .functions
        .get("subject")
        .cloned()
        .expect("function `subject` must be present");
    (result, summary)
}

#[test]
fn positive_null_checked_interior_deref_use_and_destroy_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (result, summary) = analyze(
        "\
int subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = cfl_arena_calloc(a, 1, 64);
    if (!p) {
        arena_destroy(a);
        return 0;
    }
    int v = (int)p[0];
    int rc = use_item(p);
    arena_destroy(a);
    return v + rc;
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    match result {
        UnrestrictedLegacyResult::Safe(cert) => {
            check_legacy_safety_certificate(&cert)
                .expect("Safe arena interior reading certificate must pass recheck");
        }
        other => panic!("expected Safe certificate, got: {other:?}"),
    }
}

#[test]
fn positive_multiple_interior_allocs_null_checked_and_destroy_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (result, summary) = analyze(
        "\
int subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p1 = cfl_arena_calloc(a, 1, 32);
    char *p2 = cfl_arena_calloc(a, 1, 64);
    int total = 0;
    if (p1) {
        total += (int)p1[0];
    }
    if (p2) {
        total += (int)p2[0];
    }
    arena_destroy(a);
    return total;
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    match result {
        UnrestrictedLegacyResult::Safe(cert) => {
            check_legacy_safety_certificate(&cert)
                .expect("Safe multi-allocation arena interior certificate must pass recheck");
        }
        other => panic!("expected Safe certificate, got: {other:?}"),
    }
}

#[test]
fn negative_free_interior_pointer_directly_is_unsafe_invalid_release() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
void subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return;
    }
    char *p = cfl_arena_calloc(a, 1, 64);
    q_free(p);
    arena_destroy(a);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "freeing an interior arena pointer with q_free must be Unsafe (InvalidRelease): {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::InvalidRelease { .. })),
        "expected InvalidRelease diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn negative_free_null_checked_interior_pointer_is_unsafe_invalid_release() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
void subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return;
    }
    char *p = cfl_arena_calloc(a, 1, 64);
    if (p) {
        q_free(p);
    }
    arena_destroy(a);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "freeing a NULL-checked interior arena pointer must be Unsafe (InvalidRelease): {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::InvalidRelease { .. })),
        "expected InvalidRelease diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn negative_use_interior_after_arena_destroy_is_unsafe_use_after_release() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = cfl_arena_calloc(a, 1, 64);
    arena_destroy(a);
    return use_item(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "using an interior pointer after arena_destroy must be Unsafe (UseAfterRelease): {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "expected UseAfterRelease diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn negative_deref_interior_after_arena_destroy_is_unsafe_use_after_release() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = cfl_arena_calloc(a, 1, 64);
    arena_destroy(a);
    if (p) {
        return (int)p[0];
    }
    return 0;
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "dereferencing an interior pointer after arena_destroy must be Unsafe (UseAfterRelease): {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "expected UseAfterRelease diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn negative_unchecked_nullable_interior_deref_is_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = cfl_arena_calloc(a, 1, 64);
    int v = (int)p[0];
    arena_destroy(a);
    return v;
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "dereferencing a nullable interior pointer without a NULL check must never be Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn negative_leak_arena_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = cfl_arena_calloc(a, 1, 64);
    if (!p) {
        return 0;
    }
    return (int)p[0];
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "leaking the arena must be Unsafe (Leak): {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic for unfreed arena, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn negative_alloc_from_destroyed_arena_is_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
void *subject(void) {
    struct cfl_arena *a = arena_create();
    if (!a) {
        return NULL;
    }
    arena_destroy(a);
    return cfl_arena_calloc(a, 1, 64);
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "allocating an interior pointer from a destroyed arena must never be Safe: {:?}",
        summary.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/arena_interior_reading.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "arena_interior_reading",
        "subject",
        "arena_interior_reading",
        &verdict_lock::canonical_contracts_sha256(&[("arena_interior_reading.qv", CONTRACTS_TEXT)]),
        &[
            (
                "positive_null_checked_interior_deref_use_and_destroy_certifies_safe",
                positive_null_checked_interior_deref_use_and_destroy_certifies_safe as fn(),
            ),
            (
                "positive_multiple_interior_allocs_null_checked_and_destroy_certifies_safe",
                positive_multiple_interior_allocs_null_checked_and_destroy_certifies_safe as fn(),
            ),
            (
                "negative_free_interior_pointer_directly_is_unsafe_invalid_release",
                negative_free_interior_pointer_directly_is_unsafe_invalid_release as fn(),
            ),
            (
                "negative_free_null_checked_interior_pointer_is_unsafe_invalid_release",
                negative_free_null_checked_interior_pointer_is_unsafe_invalid_release as fn(),
            ),
            (
                "negative_use_interior_after_arena_destroy_is_unsafe_use_after_release",
                negative_use_interior_after_arena_destroy_is_unsafe_use_after_release as fn(),
            ),
            (
                "negative_deref_interior_after_arena_destroy_is_unsafe_use_after_release",
                negative_deref_interior_after_arena_destroy_is_unsafe_use_after_release as fn(),
            ),
            (
                "negative_unchecked_nullable_interior_deref_is_non_safe",
                negative_unchecked_nullable_interior_deref_is_non_safe as fn(),
            ),
            (
                "negative_leak_arena_is_unsafe_leak",
                negative_leak_arena_is_unsafe_leak as fn(),
            ),
            (
                "negative_alloc_from_destroyed_arena_is_non_safe",
                negative_alloc_from_destroyed_arena_is_non_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/arena_interior_reading.verdicts.lock"));
}
