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

//! Card U13 / AA1 (§C04.15.2 / §C04.33): end-to-end integration tests for
//! `MultiParentBorrow` (`resource_return_borrowed_from_any(p1, p2, ..., nullable|nonnull)`),
//! mirroring `QCore.MultiParentBorrow`.
//!
//! Covers:
//! 1. Both parents live + use + no direct free of result -> `Safe`;
//! 2. Direct free / destroy of result -> `Unsafe` (`InvalidRelease`);
//! 3. Release of parent 1 then use of result -> `Unsafe` (`UseAfterRelease`);
//! 4. Release of parent 2 then use of result -> `Unsafe` (`UseAfterRelease`);
//! 5. Release of both parents AFTER last use of result -> `Safe`;
//! 6. Alias propagation of multi-parent borrow (destroy alias -> `Unsafe`,
//!    release parent then use alias -> `Unsafe`);
//! 7. Unknown/untracked parent fails closed -> `Unknown`, and direct free of
//!    result remains `Unsafe` (`InvalidRelease`);
//! 8. Nonnull variant (`resource_return_borrowed_from_any(p1, p2, nonnull)`)
//!    with both parents live -> `Safe`.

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

extern fn buf_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn buf_destroy(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn cfg_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn cfg_destroy(cfg: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(cfg, nullable);
    ensures normal resource_return_none();
};

extern fn resolve_config_path(path: ptr<const, u8>, cfg: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_borrowed(cfg);
    ensures normal resource_return_borrowed_from_any(path, cfg, nullable);
};

extern fn resolve_config_path_nonnull(path: ptr<const, u8>, cfg: ptr<mut, u8>) -> ptr<const, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_borrowed(cfg);
    ensures normal resource_return_borrowed_from_any(path, cfg, nonnull);
};

extern fn view_use(view: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(view);
    ensures normal resource_return_none();
};

extern fn view_destroy(view: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(view, nullable);
    ensures normal resource_return_none();
};
";

// Windows LLP64 hygiene: declare synthetic types directly instead of including
// hosted headers, avoiding plain `long` at contract positions.
const HEADER: &str = "\
#define NULL ((void *)0)
struct flb_buf { int len; };
struct flb_cfg { int flags; };
struct flb_buf *buf_create(void);
void buf_destroy(struct flb_buf *p);
struct flb_cfg *cfg_create(void);
void cfg_destroy(struct flb_cfg *cfg);
const char *resolve_config_path(const struct flb_buf *path, struct flb_cfg *cfg);
const char *resolve_config_path_nonnull(const struct flb_buf *path, struct flb_cfg *cfg);
int view_use(const char *view);
void view_destroy(const char *view);
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "fluent_bit/resolve_path.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("MultiParentBorrow test contracts must load cleanly")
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
fn both_parents_live_no_free_of_result_is_safe() {
    let summary = analyze(
        "f_both_live",
        r#"
int f_both_live(void) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return -1;
    }
    struct flb_cfg *p2 = cfg_create();
    if (p2 == NULL) {
        buf_destroy(p1);
        return -1;
    }
    const char *res = resolve_config_path(p1, p2);
    int rc = 0;
    if (res != NULL) {
        rc = view_use(res);
    }
    buf_destroy(p1);
    cfg_destroy(p2);
    return rc;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn direct_free_of_result_is_unsafe_invalid_release() {
    let summary = analyze(
        "f_direct_free",
        r#"
void f_direct_free(void) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return;
    }
    struct flb_cfg *p2 = cfg_create();
    if (p2 == NULL) {
        buf_destroy(p1);
        return;
    }
    const char *res = resolve_config_path(p1, p2);
    if (res != NULL) {
        view_destroy(res);
    }
    buf_destroy(p1);
    cfg_destroy(p2);
}
"#,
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
fn release_parent1_then_use_result_is_unsafe_use_after_release() {
    let summary = analyze(
        "f_release_p1_then_use",
        r#"
int f_release_p1_then_use(void) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return -1;
    }
    struct flb_cfg *p2 = cfg_create();
    if (p2 == NULL) {
        buf_destroy(p1);
        return -1;
    }
    const char *res = resolve_config_path(p1, p2);
    buf_destroy(p1);
    int rc = 0;
    if (res != NULL) {
        rc = view_use(res);
    }
    cfg_destroy(p2);
    return rc;
}
"#,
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
fn release_parent2_then_use_result_is_unsafe_use_after_release() {
    let summary = analyze(
        "f_release_p2_then_use",
        r#"
int f_release_p2_then_use(void) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return -1;
    }
    struct flb_cfg *p2 = cfg_create();
    if (p2 == NULL) {
        buf_destroy(p1);
        return -1;
    }
    const char *res = resolve_config_path(p1, p2);
    cfg_destroy(p2);
    int rc = 0;
    if (res != NULL) {
        rc = view_use(res);
    }
    buf_destroy(p1);
    return rc;
}
"#,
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
fn release_both_parents_after_last_use_is_safe() {
    let summary = analyze(
        "f_release_after_last_use",
        r#"
int f_release_after_last_use(void) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return -1;
    }
    struct flb_cfg *p2 = cfg_create();
    if (p2 == NULL) {
        buf_destroy(p1);
        return -1;
    }
    const char *res = resolve_config_path(p1, p2);
    int rc = 0;
    if (res != NULL) {
        rc = view_use(res);
        rc = rc + view_use(res);
    }
    cfg_destroy(p2);
    buf_destroy(p1);
    return rc;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

#[test]
fn alias_preserves_multi_parent_borrow_invalidation_and_destroy_refusal() {
    let use_after_release = analyze(
        "f_alias_use_after_release",
        r#"
int f_alias_use_after_release(void) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return -1;
    }
    struct flb_cfg *p2 = cfg_create();
    if (p2 == NULL) {
        buf_destroy(p1);
        return -1;
    }
    const char *res = resolve_config_path(p1, p2);
    const char *alias = res;
    buf_destroy(p1);
    int rc = 0;
    if (alias != NULL) {
        rc = view_use(alias);
    }
    cfg_destroy(p2);
    return rc;
}
"#,
    );
    assert_eq!(
        use_after_release.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        use_after_release.diagnostics
    );
    assert!(
        use_after_release
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
        "expected UseAfterRelease via alias, got: {:?}",
        use_after_release.diagnostics
    );

    let invalid_release = analyze(
        "f_alias_free",
        r#"
void f_alias_free(void) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return;
    }
    struct flb_cfg *p2 = cfg_create();
    if (p2 == NULL) {
        buf_destroy(p1);
        return;
    }
    const char *res = resolve_config_path(p1, p2);
    const char *alias = res;
    if (alias != NULL) {
        view_destroy(alias);
    }
    buf_destroy(p1);
    cfg_destroy(p2);
}
"#,
    );
    assert_eq!(
        invalid_release.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        invalid_release.diagnostics
    );
    assert!(
        invalid_release
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::InvalidRelease { .. })),
        "expected InvalidRelease via alias, got: {:?}",
        invalid_release.diagnostics
    );
}

#[test]
fn unknown_parent_refuses_fail_closed_and_destroy_is_still_unsafe() {
    let refused = analyze(
        "f_unknown_parent",
        r#"
int f_unknown_parent(struct flb_cfg *ext_cfg) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return -1;
    }
    const char *res = resolve_config_path(p1, ext_cfg);
    int rc = 0;
    if (res != NULL) {
        rc = view_use(res);
    }
    buf_destroy(p1);
    return rc;
}
"#,
    );
    assert_eq!(
        refused.status,
        AnalysisStatus::Unknown,
        "diagnostics: {:?}",
        refused.diagnostics
    );
    assert!(
        refused.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("multi-parent-borrow-parent-unknown")
        )),
        "expected multi-parent-borrow-parent-unknown refusal, got: {:?}",
        refused.diagnostics
    );

    let destroy_refused = analyze(
        "f_unknown_parent_free",
        r#"
void f_unknown_parent_free(struct flb_cfg *ext_cfg) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return;
    }
    const char *res = resolve_config_path(p1, ext_cfg);
    if (res != NULL) {
        view_destroy(res);
    }
    buf_destroy(p1);
}
"#,
    );
    assert_eq!(
        destroy_refused.status,
        AnalysisStatus::Unsafe,
        "diagnostics: {:?}",
        destroy_refused.diagnostics
    );
    assert!(
        destroy_refused
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::InvalidRelease { .. })),
        "expected InvalidRelease even after unknown-parent refusal, got: {:?}",
        destroy_refused.diagnostics
    );
}

#[test]
fn nonnull_variant_both_parents_live_is_safe() {
    let summary = analyze(
        "f_nonnull_both_live",
        r#"
int f_nonnull_both_live(void) {
    struct flb_buf *p1 = buf_create();
    if (p1 == NULL) {
        return -1;
    }
    struct flb_cfg *p2 = cfg_create();
    if (p2 == NULL) {
        buf_destroy(p1);
        return -1;
    }
    const char *res = resolve_config_path_nonnull(p1, p2);
    int rc = view_use(res);
    buf_destroy(p1);
    cfg_destroy(p2);
    return rc;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "diagnostics: {:?}",
        summary.diagnostics
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/multi_parent_borrow.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("multi_parent_borrow.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "multi_parent_borrow",
        "test",
        "multi_parent_borrow",
        &contracts_sha,
        &[
            (
                "both_parents_live_no_free_of_result_is_safe",
                both_parents_live_no_free_of_result_is_safe as fn(),
            ),
            (
                "direct_free_of_result_is_unsafe_invalid_release",
                direct_free_of_result_is_unsafe_invalid_release as fn(),
            ),
            (
                "release_parent1_then_use_result_is_unsafe_use_after_release",
                release_parent1_then_use_result_is_unsafe_use_after_release as fn(),
            ),
            (
                "release_parent2_then_use_result_is_unsafe_use_after_release",
                release_parent2_then_use_result_is_unsafe_use_after_release as fn(),
            ),
            (
                "release_both_parents_after_last_use_is_safe",
                release_both_parents_after_last_use_is_safe as fn(),
            ),
            (
                "alias_preserves_multi_parent_borrow_invalidation_and_destroy_refusal",
                alias_preserves_multi_parent_borrow_invalidation_and_destroy_refusal as fn(),
            ),
            (
                "unknown_parent_refuses_fail_closed_and_destroy_is_still_unsafe",
                unknown_parent_refuses_fail_closed_and_destroy_is_still_unsafe as fn(),
            ),
            (
                "nonnull_variant_both_parents_live_is_safe",
                nonnull_variant_both_parents_live_is_safe as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!("locks/multi_parent_borrow.verdicts.lock"));
}
