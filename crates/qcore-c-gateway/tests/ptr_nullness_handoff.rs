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

//! Card U12-Wire (§C04.14.3 / §C04.28): end-to-end integration tests for
//! `resource_consumed_on_nonnull_result(p, nullable|nonnull)` mirroring
//! `QCore.PtrNullnessHandoff`.
//!
//! Covers:
//! 1. Canonical `if (!v) { item_destroy(p); return NULL; } return v;` (`Safe`),
//!    both with `resource_return_owned(nullable)` and
//!    `resource_return_arena_or_owned(arena, nullable)` on a proven non-null arena;
//! 2. Double-free on the `result != NULL` branch (`Unsafe` `DoubleRelease`);
//! 3. Leak on the `result == NULL` branch (`Unsafe` `Leak`);
//! 4. Untested result (with or without freeing `p`, or overwritten before test)
//!    -> fail-closed `Unknown` (`ptr-nullness-handoff-result-untested`);
//! 5. Released `p` -> `Unsafe` `UseAfterRelease`;
//! 6. `NULL` argument under `nullable` (`Safe` `NoOp`) vs `nonnull` (`Unsafe`);
//! 7. Unknown `p` (unannotated formal or unchecked nullable handle) ->
//!    fail-closed `Unknown` (`ptr-nullness-handoff-param-unknown`).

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

extern fn item_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn item_destroy(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn variant_create_plain() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn variant_wrap_nonnull(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_consumed_on_nonnull_result(p, nonnull);
    ensures normal resource_return_owned(nullable);
};

extern fn variant_wrap_nullable(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_consumed_on_nonnull_result(p, nullable);
    ensures normal resource_return_owned(nullable);
};

extern fn variant_wrap_in_arena(arena: ptr<mut, u8>, p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(arena);
    ensures normal resource_borrowed(p);
    ensures normal resource_consumed_on_nonnull_result(p, nonnull);
    ensures normal resource_return_arena_or_owned(arena, nullable);
};

extern fn variant_wrap_nonnull_untracked_ret(p: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_consumed_on_nonnull_result(p, nonnull);
    ensures normal resource_return_none();
};

extern fn variant_lookup_untracked() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};
";

const HEADER: &str = "\
#define NULL ((void *)0)
struct item { int tag; };
struct variant { struct item *inner; };
struct arena { int id; };
struct item *item_create(void);
void item_destroy(struct item *p);
struct variant *variant_create_plain(void);
struct variant *variant_wrap_nonnull(struct item *p);
struct variant *variant_wrap_nullable(struct item *p);
struct variant *variant_wrap_in_arena(struct arena *arena, struct item *p);
struct variant *variant_wrap_nonnull_untracked_ret(struct item *p);
struct variant *variant_lookup_untracked(void);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "ptr_nullness_handoff.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("ptr_nullness_handoff fixture contracts load")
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
fn canonical_split_frees_on_null_only_is_safe() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct item *p = item_create();
    if (!p) {
        return NULL;
    }
    struct variant *v = variant_wrap_nonnull(p);
    if (!v) {
        item_destroy(p);
        return NULL;
    }
    return v;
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
fn canonical_arena_or_owned_nonnull_arena_split_is_safe() {
    let summary = analyze(
        "\
int test(struct arena *arena) {
    if (!arena) {
        return -1;
    }
    struct item *p = item_create();
    if (!p) {
        return -1;
    }
    struct variant *v = variant_wrap_in_arena(arena, p);
    if (!v) {
        item_destroy(p);
        return -1;
    }
    return 0;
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
fn double_free_on_nonnull_branch_is_unsafe_double_release() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct item *p = item_create();
    if (!p) {
        return NULL;
    }
    struct variant *v = variant_wrap_nonnull(p);
    if (v != NULL) {
        item_destroy(p);
        return v;
    }
    item_destroy(p);
    return NULL;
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
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::DoubleRelease { .. })),
        "expected DoubleRelease diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn leak_on_null_branch_is_unsafe_leak() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct item *p = item_create();
    if (!p) {
        return NULL;
    }
    struct variant *v = variant_wrap_nonnull(p);
    if (!v) {
        return NULL;
    }
    return v;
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
fn untested_result_without_free_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct item *p = item_create();
    if (!p) {
        return NULL;
    }
    struct variant *v = variant_wrap_nonnull(p);
    return v;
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
                if description.contains("ptr-nullness-handoff-result-untested")
        )),
        "expected ptr-nullness-handoff-result-untested diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn untested_result_with_free_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct item *p = item_create();
    if (!p) {
        return NULL;
    }
    struct variant *v = variant_wrap_nonnull(p);
    item_destroy(p);
    return v;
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
                if description.contains("ptr-nullness-handoff-result-untested")
        )),
        "expected ptr-nullness-handoff-result-untested diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn overwritten_result_before_test_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
int test(void) {
    struct item *p = item_create();
    if (!p) {
        return -1;
    }
    struct variant *v = variant_wrap_nonnull_untracked_ret(p);
    v = variant_lookup_untracked();
    if (!v) {
        return -1;
    }
    return 0;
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
                if description.contains("ptr-nullness-handoff-result-untested")
        )),
        "expected ptr-nullness-handoff-result-untested diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn released_param_is_unsafe_use_after_release() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct item *p = item_create();
    if (!p) {
        return NULL;
    }
    item_destroy(p);
    struct variant *v = variant_wrap_nonnull(p);
    if (!v) {
        return NULL;
    }
    return v;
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
fn null_arg_nullable_is_safe_noop() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct variant *v = variant_wrap_nullable(NULL);
    if (!v) {
        return NULL;
    }
    return v;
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
fn null_arg_nonnull_is_unsafe_custody_conflict() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct variant *v = variant_wrap_nonnull(NULL);
    if (!v) {
        return NULL;
    }
    return v;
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
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::CustodyConflict { .. })),
        "expected CustodyConflict diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unannotated_formal_param_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
struct variant *test(struct item *p) {
    struct variant *v = variant_wrap_nonnull(p);
    if (!v) {
        return NULL;
    }
    return v;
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
                if description.contains("ptr-nullness-handoff-param-unknown")
        )),
        "expected ptr-nullness-handoff-param-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unchecked_nullable_param_refuses_fail_closed_unknown() {
    let summary = analyze(
        "\
struct variant *test(void) {
    struct item *p = item_create();
    struct variant *v = variant_wrap_nonnull(p);
    if (!v) {
        return NULL;
    }
    return v;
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
                if description.contains("ptr-nullness-handoff-param-unknown")
        )),
        "expected ptr-nullness-handoff-param-unknown diagnostic, got: {:?}",
        summary.diagnostics
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/ptr_nullness_handoff.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("ptr_nullness_handoff.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "ptr_nullness_handoff",
        "test",
        "ptr_nullness_handoff",
        &contracts_sha,
        &[
            (
                "canonical_split_frees_on_null_only_is_safe",
                canonical_split_frees_on_null_only_is_safe as fn(),
            ),
            (
                "canonical_arena_or_owned_nonnull_arena_split_is_safe",
                canonical_arena_or_owned_nonnull_arena_split_is_safe as fn(),
            ),
            (
                "double_free_on_nonnull_branch_is_unsafe_double_release",
                double_free_on_nonnull_branch_is_unsafe_double_release as fn(),
            ),
            (
                "leak_on_null_branch_is_unsafe_leak",
                leak_on_null_branch_is_unsafe_leak as fn(),
            ),
            (
                "untested_result_without_free_refuses_fail_closed_unknown",
                untested_result_without_free_refuses_fail_closed_unknown as fn(),
            ),
            (
                "untested_result_with_free_refuses_fail_closed_unknown",
                untested_result_with_free_refuses_fail_closed_unknown as fn(),
            ),
            (
                "overwritten_result_before_test_refuses_fail_closed_unknown",
                overwritten_result_before_test_refuses_fail_closed_unknown as fn(),
            ),
            (
                "released_param_is_unsafe_use_after_release",
                released_param_is_unsafe_use_after_release as fn(),
            ),
            (
                "null_arg_nullable_is_safe_noop",
                null_arg_nullable_is_safe_noop as fn(),
            ),
            (
                "null_arg_nonnull_is_unsafe_custody_conflict",
                null_arg_nonnull_is_unsafe_custody_conflict as fn(),
            ),
            (
                "unannotated_formal_param_refuses_fail_closed_unknown",
                unannotated_formal_param_refuses_fail_closed_unknown as fn(),
            ),
            (
                "unchecked_nullable_param_refuses_fail_closed_unknown",
                unchecked_nullable_param_refuses_fail_closed_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ptr_nullness_handoff.verdicts.lock"));
}
