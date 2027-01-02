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

//! Card W47-ARENA-POOL-RESULT-MODE conformance tests.
//!
//! Verifies the fail-closed arena/pool result custody boundary for both
//! `resource_return_arena_or_owned(arena, nullable)` and
//! `resource_return_interior(arena, nullable)`, matching
//! `QCore.ArenaPoolResultMode`:
//!
//! - Negative fail-closed controls:
//!   1. Passing an arena-allocated pointer (or an alias of it) to `q_free(p)`
//!      stays non-`Safe` (`Unsafe` / `InvalidRelease`).
//!   2. Using an arena-allocated pointer after `arena_destroy(a)` (via a
//!      borrowed call or direct dereference) stays non-`Safe` (`Unsafe` /
//!      `UseAfterRelease`).
//!   3. Leaking the arena `a` itself without `arena_destroy(a)` is `Unsafe`
//!      (`Leak`).
//!   4. Allocating from an already-destroyed arena stays non-`Safe`
//!      (`UseAfterRelease`), and calling an uncontracted `arena_reset(a)` stays
//!      fail-closed `Unknown`.
//! - Positive controls:
//!   5. Allocating one or multiple blocks from a live arena, using them while
//!   the arena is live, and destroying the arena cleanly certifies `Safe`
//!   with certificate recheck.
//!   6. Calling `arena_alloc((struct Arena *)0, 64)` under `ArenaOrOwned` and
//!   freeing the standalone heap result with `q_free(p)` certifies `Safe`.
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
struct Arena {
    unsigned int capacity;
    unsigned int used;
};
struct Arena *arena_create(void);
void arena_destroy(struct Arena *arena);
void *arena_alloc(struct Arena *arena, size_t size);
char *arena_interior_alloc(struct Arena *arena, size_t size);
void arena_reset(struct Arena *arena);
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

extern fn arena_alloc(arena: ptr<mut, u8>, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};

extern fn arena_interior_alloc(arena: ptr<mut, u8>, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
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
            eprintln!("skipping Clang-dependent arena pool result mode test: {reason}");
            false
        }
    }
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "arena_pool_result_mode.qv".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]))
    .expect("arena pool result mode test contracts must load cleanly")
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
fn positive_arena_or_owned_alloc_use_destroy_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (result, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    void *p = arena_alloc(a, 64);
    int rc = use_item(p);
    arena_destroy(a);
    return rc;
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
                .expect("Safe arena pool certificate must pass independent recheck");
        }
        other => panic!("expected Safe certificate, got: {other:?}"),
    }
}

#[test]
fn positive_arena_or_owned_multiple_allocs_use_destroy_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (result, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    void *p1 = arena_alloc(a, 32);
    void *p2 = arena_alloc(a, 64);
    int r1 = use_item(p1);
    int r2 = use_item(p2);
    arena_destroy(a);
    return r1 + r2;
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
                .expect("Safe multi-allocation arena certificate must pass recheck");
        }
        other => panic!("expected Safe certificate, got: {other:?}"),
    }
}

#[test]
fn positive_interior_arena_alloc_use_destroy_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (result, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = arena_interior_alloc(a, 64);
    int rc = use_item(p);
    arena_destroy(a);
    return rc;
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
                .expect("Safe interior arena certificate must pass recheck");
        }
        other => panic!("expected Safe certificate, got: {other:?}"),
    }
}

#[test]
fn positive_arena_or_owned_null_arena_freed_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (result, summary) = analyze(
        "\
int subject(void) {
    void *p = arena_alloc(NULL, 64);
    int rc = use_item(p);
    q_free(p);
    return rc;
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
                .expect("Safe null-arena heap-owned certificate must pass recheck");
        }
        other => panic!("expected Safe certificate, got: {other:?}"),
    }
}

#[test]
fn negative_free_arena_or_owned_result_is_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
void subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return;
    }
    void *p = arena_alloc(a, 64);
    q_free(p);
    arena_destroy(a);
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "passing an arena-allocated pointer to q_free must never be Safe: {:?}",
        summary.diagnostics
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe (InvalidRelease), got: {:?}",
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
fn negative_free_arena_or_owned_alias_is_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
void subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return;
    }
    void *p = arena_alloc(a, 64);
    void *q = p;
    q_free(q);
    arena_destroy(a);
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "passing an alias of an arena-allocated pointer to q_free must never be Safe: {:?}",
        summary.diagnostics
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe (InvalidRelease), got: {:?}",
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
fn negative_free_interior_arena_result_is_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
void subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return;
    }
    char *p = arena_interior_alloc(a, 64);
    q_free(p);
    arena_destroy(a);
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "passing an interior arena-allocated pointer to q_free must never be Safe: {:?}",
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
fn negative_use_after_arena_destroy_arena_or_owned_is_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    void *p = arena_alloc(a, 64);
    arena_destroy(a);
    return use_item(p);
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "using an arena-allocated pointer after arena_destroy must never be Safe: {:?}",
        summary.diagnostics
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe (UseAfterRelease), got: {:?}",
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
fn negative_use_after_arena_destroy_interior_is_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = arena_interior_alloc(a, 64);
    arena_destroy(a);
    return use_item(p);
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "using an interior arena pointer after arena_destroy must never be Safe: {:?}",
        summary.diagnostics
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe (UseAfterRelease), got: {:?}",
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
fn negative_deref_after_arena_destroy_is_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = arena_interior_alloc(a, 64);
    arena_destroy(a);
    if (p) {
        return (int)p[0];
    }
    return 0;
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "dereferencing an arena-allocated pointer after arena_destroy must never be Safe: {:?}",
        summary.diagnostics
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe (UseAfterRelease), got: {:?}",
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
fn negative_leak_arena_itself_arena_or_owned_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    void *p = arena_alloc(a, 64);
    return use_item(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "leaking the arena itself must be Unsafe (Leak): {:?}",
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
fn negative_leak_arena_itself_interior_is_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    char *p = arena_interior_alloc(a, 64);
    return use_item(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "leaking the arena itself must be Unsafe (Leak): {:?}",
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
    struct Arena *a = arena_create();
    if (!a) {
        return NULL;
    }
    arena_destroy(a);
    return arena_alloc(a, 64);
}
",
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "allocating from an already-destroyed arena must never be Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn negative_uncontracted_arena_reset_is_unknown() {
    if !clang_available() {
        return;
    }
    let (_, summary) = analyze(
        "\
int subject(void) {
    struct Arena *a = arena_create();
    if (!a) {
        return 0;
    }
    void *p = arena_alloc(a, 64);
    arena_reset(a);
    int rc = use_item(p);
    arena_destroy(a);
    return rc;
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "calling uncontracted arena_reset must stay fail-closed Unknown: {:?}",
        summary.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/arena_pool_result_mode.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "arena_pool_result_mode",
        "subject",
        "arena_pool_result_mode",
        &verdict_lock::canonical_contracts_sha256(&[("arena_pool_result_mode.qv", CONTRACTS_TEXT)]),
        &[
            (
                "positive_arena_or_owned_alloc_use_destroy_certifies_safe",
                positive_arena_or_owned_alloc_use_destroy_certifies_safe as fn(),
            ),
            (
                "positive_arena_or_owned_multiple_allocs_use_destroy_certifies_safe",
                positive_arena_or_owned_multiple_allocs_use_destroy_certifies_safe as fn(),
            ),
            (
                "positive_interior_arena_alloc_use_destroy_certifies_safe",
                positive_interior_arena_alloc_use_destroy_certifies_safe as fn(),
            ),
            (
                "positive_arena_or_owned_null_arena_freed_certifies_safe",
                positive_arena_or_owned_null_arena_freed_certifies_safe as fn(),
            ),
            (
                "negative_free_arena_or_owned_result_is_non_safe",
                negative_free_arena_or_owned_result_is_non_safe as fn(),
            ),
            (
                "negative_free_arena_or_owned_alias_is_non_safe",
                negative_free_arena_or_owned_alias_is_non_safe as fn(),
            ),
            (
                "negative_free_interior_arena_result_is_non_safe",
                negative_free_interior_arena_result_is_non_safe as fn(),
            ),
            (
                "negative_use_after_arena_destroy_arena_or_owned_is_non_safe",
                negative_use_after_arena_destroy_arena_or_owned_is_non_safe as fn(),
            ),
            (
                "negative_use_after_arena_destroy_interior_is_non_safe",
                negative_use_after_arena_destroy_interior_is_non_safe as fn(),
            ),
            (
                "negative_deref_after_arena_destroy_is_non_safe",
                negative_deref_after_arena_destroy_is_non_safe as fn(),
            ),
            (
                "negative_leak_arena_itself_arena_or_owned_is_unsafe_leak",
                negative_leak_arena_itself_arena_or_owned_is_unsafe_leak as fn(),
            ),
            (
                "negative_leak_arena_itself_interior_is_unsafe_leak",
                negative_leak_arena_itself_interior_is_unsafe_leak as fn(),
            ),
            (
                "negative_alloc_from_destroyed_arena_is_non_safe",
                negative_alloc_from_destroyed_arena_is_non_safe as fn(),
            ),
            (
                "negative_uncontracted_arena_reset_is_unknown",
                negative_uncontracted_arena_reset_is_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/arena_pool_result_mode.verdicts.lock"));
}
