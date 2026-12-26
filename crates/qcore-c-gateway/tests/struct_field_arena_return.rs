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

//! Card U11 / Z1 (§C04.24.2 / §C04.32): end-to-end integration tests for
//! `StructFieldArenaReturn` (`resource_return_arena_or_owned(base.field, nullable|nonnull)`),
//! mirroring `QCore.StructFieldArenaReturn`.
//!
//! Covers:
//! 1. Proved-NULL `base->field` + `destroy(p)` -> `Safe` (fresh owned custody);
//! 2. Proved-NULL `base->field` without `destroy(p)` -> `Unsafe` (`Leak`);
//! 3. Proved-nonnull `base->field` without `destroy(p)` -> `Safe` (arena-borrowed);
//! 4. Proved-nonnull `base->field` + direct `destroy(p)` -> `Unsafe` (`InvalidRelease`);
//! 5. Undecided `base` or `base->field` nullness, `NULL` base, and field mutated
//!    across an intervening call without `resource_field_unchanged` -> fail-closed
//!    `Unknown` (`struct-field-arena-nullness-undecided`);
//! 6. Intervening call with `resource_field_unchanged(builder, arena)` preserves
//!    proved field nullness -> `Safe`;
//! 7. Tracked `builder` + tracked `arena` (`b->arena = arena; p = kvlist_create(b);`
//!    then `arena_destroy(arena); use_item(p);`) -> `Unsafe` (`UseAfterRelease`).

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

extern fn builder_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn builder_destroy(builder: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(builder, nullable);
    ensures normal resource_return_none();
};

extern fn kvlist_create(builder: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.arena, nullable);
};

extern fn kvlist_create_nonnull(builder: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_arena_or_owned(builder.arena, nonnull);
};

extern fn kvlist_destroy(kv: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(kv, nullable);
    ensures normal resource_return_none();
};

extern fn kvlist_use(kv: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(kv);
    ensures normal resource_return_none();
};

extern fn builder_mutate(builder: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_return_none();
};

extern fn builder_inspect_arena_unchanged(builder: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(builder);
    ensures normal resource_field_unchanged(builder, arena);
    ensures normal resource_return_none();
};
";

// Windows LLP64 hygiene: declare synthetic types directly instead of including
// hosted headers, avoiding plain `long` at contract positions.
const HEADER: &str = "\
#define NULL ((void *)0)
struct cfl_arena { int capacity; };
struct json_cfl_builder { struct cfl_arena *arena; int flags; };
struct cfl_kvlist { int count; };
struct cfl_arena *arena_create(void);
void arena_destroy(struct cfl_arena *arena);
struct json_cfl_builder *builder_create(void);
void builder_destroy(struct json_cfl_builder *builder);
struct cfl_kvlist *kvlist_create(struct json_cfl_builder *builder);
struct cfl_kvlist *kvlist_create_nonnull(struct json_cfl_builder *builder);
void kvlist_destroy(struct cfl_kvlist *kv);
int kvlist_use(struct cfl_kvlist *kv);
void builder_mutate(struct json_cfl_builder *builder);
int builder_inspect_arena_unchanged(struct json_cfl_builder *builder);
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "fluent_bit/otel_builder.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("StructFieldArenaReturn test contracts must load cleanly")
}

fn analyze(name: &str, body: &str) -> LegacyFunctionSummary {
    let contracts = load_contracts();
    let source = format!("{HEADER}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, name, &contracts)
        .expect("C11 translation unit should parse and analyze");
    let program = match &result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        UnrestrictedLegacyResult::Unknown { partial: None, .. } => {
            panic!("expected partial summary for `{name}`")
        }
    };
    let summary = program
        .functions
        .get(name)
        .cloned()
        .unwrap_or_else(|| panic!("missing function summary for `{name}`"));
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
fn proved_null_field_guard_with_destroy_is_safe() {
    let summary = analyze(
        "f_null_guard_free",
        r#"
void f_null_guard_free(struct json_cfl_builder *builder) {
    if (builder == NULL) {
        return;
    }
    if (builder->arena == NULL) {
        struct cfl_kvlist *kv = kvlist_create(builder);
        if (kv != NULL) {
            kvlist_use(kv);
            kvlist_destroy(kv);
        }
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "proved-NULL builder->arena with destroy must be Safe, got: {:?}",
        summary
    );
}

#[test]
fn proved_null_field_assignment_with_destroy_is_safe() {
    let summary = analyze(
        "f_null_assign_free",
        r#"
void f_null_assign_free(void) {
    struct json_cfl_builder *builder = builder_create();
    if (builder == NULL) {
        return;
    }
    builder->arena = NULL;
    struct cfl_kvlist *kv = kvlist_create_nonnull(builder);
    kvlist_use(kv);
    kvlist_destroy(kv);
    builder_destroy(builder);
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "proved-NULL builder->arena assignment with destroy must be Safe, got: {:?}",
        summary
    );
}

#[test]
fn proved_null_field_without_destroy_is_unsafe_leak() {
    let summary = analyze(
        "f_null_guard_leak",
        r#"
void f_null_guard_leak(struct json_cfl_builder *builder) {
    if (builder == NULL) {
        return;
    }
    if (builder->arena == NULL) {
        struct cfl_kvlist *kv = kvlist_create_nonnull(builder);
        kvlist_use(kv);
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "proved-NULL builder->arena without destroy must be Unsafe (Leak), got: {:?}",
        summary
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
fn proved_nonnull_field_guard_without_destroy_is_safe() {
    let summary = analyze(
        "f_nonnull_guard_nofree",
        r#"
void f_nonnull_guard_nofree(struct json_cfl_builder *builder) {
    if (builder == NULL) {
        return;
    }
    if (builder->arena != NULL) {
        struct cfl_kvlist *kv = kvlist_create(builder);
        if (kv != NULL) {
            kvlist_use(kv);
        }
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "proved-nonnull builder->arena without destroy must be Safe, got: {:?}",
        summary
    );
}

#[test]
fn proved_nonnull_field_guard_with_direct_destroy_is_unsafe() {
    let summary = analyze(
        "f_nonnull_guard_free",
        r#"
void f_nonnull_guard_free(struct json_cfl_builder *builder) {
    if (builder == NULL) {
        return;
    }
    if (builder->arena != NULL) {
        struct cfl_kvlist *kv = kvlist_create_nonnull(builder);
        kvlist_destroy(kv);
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "proved-nonnull builder->arena with direct destroy must be Unsafe (InvalidRelease), got: {:?}",
        summary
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
fn undecided_field_nullness_refuses_fail_closed_unknown() {
    let summary = analyze(
        "f_undecided_field",
        r#"
void f_undecided_field(struct json_cfl_builder *builder) {
    if (builder == NULL) {
        return;
    }
    struct cfl_kvlist *kv = kvlist_create(builder);
    if (kv != NULL) {
        kvlist_use(kv);
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "undecided builder->arena nullness must refuse fail-closed as Unknown, got: {:?}",
        summary
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("struct-field-arena-nullness-undecided")
        )),
        "expected struct-field-arena-nullness-undecided diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn undecided_base_pointer_nullness_refuses_fail_closed_unknown() {
    let summary = analyze(
        "f_undecided_base",
        r#"
void f_undecided_base(struct json_cfl_builder *builder) {
    struct cfl_kvlist *kv = kvlist_create(builder);
    if (kv != NULL) {
        kvlist_use(kv);
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "undecided builder nullness must refuse fail-closed as Unknown, got: {:?}",
        summary
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("struct-field-arena-nullness-undecided")
        )),
        "expected struct-field-arena-nullness-undecided diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn null_base_pointer_refuses_fail_closed_unknown() {
    let summary = analyze(
        "f_null_base",
        r#"
void f_null_base(void) {
    struct cfl_kvlist *kv = kvlist_create(NULL);
    if (kv != NULL) {
        kvlist_use(kv);
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "NULL builder must refuse fail-closed as Unknown, got: {:?}",
        summary
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("struct-field-arena-nullness-undecided")
        )),
        "expected struct-field-arena-nullness-undecided diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn intervening_mutating_call_invalidates_field_nullness_fail_closed() {
    let summary = analyze(
        "f_mutated_across_call",
        r#"
void f_mutated_across_call(struct json_cfl_builder *builder) {
    if (builder == NULL) {
        return;
    }
    if (builder->arena != NULL) {
        builder_mutate(builder);
        struct cfl_kvlist *kv = kvlist_create(builder);
        if (kv != NULL) {
            kvlist_use(kv);
        }
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "intervening call without resource_field_unchanged must invalidate builder->arena and refuse Unknown, got: {:?}",
        summary
    );
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("struct-field-arena-nullness-undecided")
        )),
        "expected struct-field-arena-nullness-undecided diagnostic, got: {:?}",
        summary.diagnostics
    );
}

#[test]
fn intervening_field_unchanged_call_preserves_proved_field_nullness() {
    let summary = analyze(
        "f_unchanged_across_call",
        r#"
void f_unchanged_across_call(struct json_cfl_builder *builder) {
    if (builder == NULL) {
        return;
    }
    if (builder->arena != NULL) {
        builder_inspect_arena_unchanged(builder);
        struct cfl_kvlist *kv = kvlist_create(builder);
        if (kv != NULL) {
            kvlist_use(kv);
        }
    }
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "intervening call with resource_field_unchanged(builder, arena) must preserve proved nonnull and stay Safe, got: {:?}",
        summary
    );
}

#[test]
fn tracked_arena_use_after_arena_destroy_is_unsafe() {
    let summary = analyze(
        "f_use_after_arena_destroy",
        r#"
void f_use_after_arena_destroy(void) {
    struct cfl_arena *arena = arena_create();
    if (arena == NULL) {
        return;
    }
    struct json_cfl_builder *builder = builder_create();
    if (builder == NULL) {
        arena_destroy(arena);
        return;
    }
    builder->arena = arena;
    struct cfl_kvlist *kv = kvlist_create_nonnull(builder);
    arena_destroy(arena);
    kvlist_use(kv);
    builder_destroy(builder);
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "using arena-borrowed handle after arena_destroy must be Unsafe (UseAfterRelease), got: {:?}",
        summary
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

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/struct_field_arena_return.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("struct_field_arena_return.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "struct_field_arena_return",
        "test",
        "struct_field_arena_return",
        &contracts_sha,
        &[
            (
                "proved_null_field_guard_with_destroy_is_safe",
                proved_null_field_guard_with_destroy_is_safe as fn(),
            ),
            (
                "proved_null_field_assignment_with_destroy_is_safe",
                proved_null_field_assignment_with_destroy_is_safe as fn(),
            ),
            (
                "proved_null_field_without_destroy_is_unsafe_leak",
                proved_null_field_without_destroy_is_unsafe_leak as fn(),
            ),
            (
                "proved_nonnull_field_guard_without_destroy_is_safe",
                proved_nonnull_field_guard_without_destroy_is_safe as fn(),
            ),
            (
                "proved_nonnull_field_guard_with_direct_destroy_is_unsafe",
                proved_nonnull_field_guard_with_direct_destroy_is_unsafe as fn(),
            ),
            (
                "undecided_field_nullness_refuses_fail_closed_unknown",
                undecided_field_nullness_refuses_fail_closed_unknown as fn(),
            ),
            (
                "undecided_base_pointer_nullness_refuses_fail_closed_unknown",
                undecided_base_pointer_nullness_refuses_fail_closed_unknown as fn(),
            ),
            (
                "null_base_pointer_refuses_fail_closed_unknown",
                null_base_pointer_refuses_fail_closed_unknown as fn(),
            ),
            (
                "intervening_mutating_call_invalidates_field_nullness_fail_closed",
                intervening_mutating_call_invalidates_field_nullness_fail_closed as fn(),
            ),
            (
                "intervening_field_unchanged_call_preserves_proved_field_nullness",
                intervening_field_unchanged_call_preserves_proved_field_nullness as fn(),
            ),
            (
                "tracked_arena_use_after_arena_destroy_is_unsafe",
                tracked_arena_use_after_arena_destroy_is_unsafe as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!(
        "locks/struct_field_arena_return.verdicts.lock"
    ));
}
