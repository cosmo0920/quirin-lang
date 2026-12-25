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

//! Card U3 (§C04.24): arena-conditional return custody
//! (`resource_return_arena_or_owned(arena, nullable|nonnull)`).
//!
//! Verifies all three nullness classes strictly fail-closed:
//! 1. Proven `NULL` arena (`NULL`, `0`, known-null variable): mints a fresh
//!    heap-owned obligation (`Safe` when destroyed, `Unsafe` leak if omitted).
//! 2. Proven non-null arena (`&local`, known non-null tracked handle, guarded
//!    `arena != NULL`): returns an arena-borrowed handle (`Safe` without
//!    destroy, `Unsafe` `InvalidRelease` if directly destroyed, `Unsafe`
//!    `UseAfterRelease` if used after `arena_destroy`).
//! 3. Undecided arena nullness (unguarded pointer formal, nullable tracked
//!    arena without null check): refuses fail-closed as `Unknown`
//!    (`arena-nullness-undecided`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS_QV: &str = "\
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

extern fn create_in(arena: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};

extern fn destroy(p: ptr<mut, u8>) -> unit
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

const HEADER: &str = "\
#define NULL ((void *)0)
struct arena {
    int capacity;
    int used;
};
struct arena *arena_create(void);
void arena_destroy(struct arena *arena);
void *create_in(struct arena *arena);
void destroy(void *p);
int use_item(void *p);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "arena_conditional_return.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("arena-conditional return contracts load")
}

fn analyze(body: &str) -> LegacyFunctionSummary {
    let source = format!("{HEADER}\n{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "test",
        &contracts(),
    )
    .expect("fixture compiles");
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
        .get("test")
        .cloned()
        .expect("function `test` present");
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", summary.status),
        summary
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
    );
    summary
}

#[test]
fn null_arena_with_destroy_is_safe() {
    let summary = analyze(
        "\
void test(void) {
    void *p = create_in(NULL);
    destroy(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn literal_zero_arena_with_destroy_is_safe() {
    let summary = analyze(
        "\
void test(void) {
    void *p = create_in(0);
    destroy(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn known_null_variable_arena_with_destroy_is_safe() {
    let summary = analyze(
        "\
void test(void) {
    struct arena *a = NULL;
    void *p = create_in(a);
    destroy(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn null_arena_without_destroy_is_unsafe_leak() {
    let summary = analyze(
        "\
void test(void) {
    void *p = create_in(NULL);
    use_item(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn address_of_local_arena_without_destroy_is_safe() {
    let summary = analyze(
        "\
void test(void) {
    struct arena a;
    void *p = create_in(&a);
    use_item(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn address_of_local_arena_with_destroy_is_unsafe_invalid_release() {
    let summary = analyze(
        "\
void test(void) {
    struct arena a;
    void *p = create_in(&a);
    destroy(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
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
fn tracked_nonnull_arena_without_destroy_is_safe() {
    let summary = analyze(
        "\
void test(void) {
    struct arena *a = arena_create();
    if (!a) {
        return;
    }
    void *p = create_in(a);
    use_item(p);
    arena_destroy(a);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn tracked_nonnull_arena_with_destroy_is_unsafe_invalid_release() {
    let summary = analyze(
        "\
void test(void) {
    struct arena *a = arena_create();
    if (!a) {
        return;
    }
    void *p = create_in(a);
    destroy(p);
    arena_destroy(a);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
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
fn tracked_arena_use_after_arena_destroy_is_unsafe() {
    let summary = analyze(
        "\
void test(void) {
    struct arena *a = arena_create();
    if (!a) {
        return;
    }
    void *p = create_in(a);
    arena_destroy(a);
    use_item(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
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
fn guarded_nonnull_formal_arena_without_destroy_is_safe() {
    let summary = analyze(
        "\
void test(struct arena *arena) {
    if (arena != NULL) {
        void *p = create_in(arena);
        use_item(p);
    }
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn guarded_nonnull_formal_arena_with_destroy_is_unsafe() {
    let summary = analyze(
        "\
void test(struct arena *arena) {
    if (arena != NULL) {
        void *p = create_in(arena);
        destroy(p);
    }
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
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
fn unguarded_formal_arena_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
void test(struct arena *arena) {
    void *p = create_in(arena);
    use_item(p);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("arena-nullness-undecided")
        )),
        "expected arena-nullness-undecided diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unguarded_nullable_tracked_arena_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
void test(void) {
    struct arena *a = arena_create();
    void *p = create_in(a);
    use_item(p);
    arena_destroy(a);
}
",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("arena-nullness-undecided")
        )),
        "expected arena-nullness-undecided diagnostic, got: {:?}",
        summary.diagnostics
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/arena_conditional_return.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("arena_conditional_return.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "arena_conditional_return",
        "test",
        "arena_conditional_return",
        &contracts_sha,
        &[
            (
                "null_arena_with_destroy_is_safe",
                null_arena_with_destroy_is_safe as fn(),
            ),
            (
                "literal_zero_arena_with_destroy_is_safe",
                literal_zero_arena_with_destroy_is_safe as fn(),
            ),
            (
                "known_null_variable_arena_with_destroy_is_safe",
                known_null_variable_arena_with_destroy_is_safe as fn(),
            ),
            (
                "null_arena_without_destroy_is_unsafe_leak",
                null_arena_without_destroy_is_unsafe_leak as fn(),
            ),
            (
                "address_of_local_arena_without_destroy_is_safe",
                address_of_local_arena_without_destroy_is_safe as fn(),
            ),
            (
                "address_of_local_arena_with_destroy_is_unsafe_invalid_release",
                address_of_local_arena_with_destroy_is_unsafe_invalid_release as fn(),
            ),
            (
                "tracked_nonnull_arena_without_destroy_is_safe",
                tracked_nonnull_arena_without_destroy_is_safe as fn(),
            ),
            (
                "tracked_nonnull_arena_with_destroy_is_unsafe_invalid_release",
                tracked_nonnull_arena_with_destroy_is_unsafe_invalid_release as fn(),
            ),
            (
                "tracked_arena_use_after_arena_destroy_is_unsafe",
                tracked_arena_use_after_arena_destroy_is_unsafe as fn(),
            ),
            (
                "guarded_nonnull_formal_arena_without_destroy_is_safe",
                guarded_nonnull_formal_arena_without_destroy_is_safe as fn(),
            ),
            (
                "guarded_nonnull_formal_arena_with_destroy_is_unsafe",
                guarded_nonnull_formal_arena_with_destroy_is_unsafe as fn(),
            ),
            (
                "unguarded_formal_arena_refuses_fail_closed_unknown",
                unguarded_formal_arena_refuses_fail_closed_unknown as fn(),
            ),
            (
                "unguarded_nullable_tracked_arena_refuses_fail_closed_unknown",
                unguarded_nullable_tracked_arena_refuses_fail_closed_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/arena_conditional_return.verdicts.lock"));
}
