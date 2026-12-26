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

//! Card U15 / Y1 (§C04.25.2 / §C04.31): end-to-end integration tests for
//! `ConditionalRelease` (`resource_released_on_return(p, op, val, nullable|nonnull)`),
//! mirroring `QCore.ConditionalRelease`.
//!
//! Covers:
//! 1. Proved-true release branch (`rc == 0` -> discharged, `Safe`) and
//!    proved-false keep branch with fallback free (`rc != 0` -> `free(s)`, `Safe`);
//! 2. Proved-true double-free (`if (rc == 0) { free(s); }` -> `Unsafe`);
//! 3. Proved-false leak (`if (rc != 0) { return -1; }` without freeing -> `Unsafe`);
//! 4. Unproved / untested / discarded / overwritten / incomparable return guard
//!    -> fail-closed `Unknown` (`conditional-release-result-untested`);
//! 5. `NULL` under `nullable` (`Safe`) vs `nonnull` (`Unsafe`), double-destroy
//!    on already-released pointer (`Unsafe`), and unknown parameter (`Unknown`);
//! 6. Inequality release predicate (`ge 0`).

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

extern fn session_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn session_destroy_eq0_nullable(session: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(session);
    ensures normal resource_released_on_return(session, eq, 0, nullable);
    ensures normal resource_return_none();
};

extern fn session_destroy_eq0_nonnull(session: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(session);
    ensures normal resource_released_on_return(session, eq, 0, nonnull);
    ensures normal resource_return_none();
};

extern fn session_destroy_ge0_nullable(session: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(session);
    ensures normal resource_released_on_return(session, ge, 0, nullable);
    ensures normal resource_return_none();
};

extern fn free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

// Windows LLP64 hygiene: declare synthetic types and `free` directly instead of
// including hosted headers, avoiding plain `long` at contract positions.
const HEADER: &str = "\
#define NULL ((void *)0)
struct flb_tls_session { int id; };
struct flb_tls_session *session_create(void);
int session_destroy_eq0_nullable(struct flb_tls_session *session);
int session_destroy_eq0_nonnull(struct flb_tls_session *session);
int session_destroy_ge0_nullable(struct flb_tls_session *session);
void free(void *p);
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([("fluent_bit/flb_tls.qv".to_owned(), CONTRACTS_QV.to_owned())]);
    load_resource_contract_sources(&sources)
        .expect("ConditionalRelease test contracts must load cleanly")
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
fn safe_proved_true_release_and_proved_false_fallback_free() {
    let summary = analyze(
        "canonical_split_destroy",
        r#"
int canonical_split_destroy(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_eq0_nullable(s);
    if (rc != 0) {
        free(s);
        return -1;
    }
    return 0;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "expected Safe on canonical split-branch destroy, got diagnostics: {:?}",
        summary.diagnostics
    );

    let eq_branch = analyze(
        "eq_branch_destroy",
        r#"
int eq_branch_destroy(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_eq0_nullable(s);
    if (rc == 0) {
        return 0;
    }
    free(s);
    return rc;
}
"#,
    );
    assert_eq!(
        eq_branch.status,
        AnalysisStatus::Safe,
        "expected Safe on eq-branch release + fallback free, got diagnostics: {:?}",
        eq_branch.diagnostics
    );
}

#[test]
fn unsafe_proved_false_leak() {
    let summary = analyze(
        "keep_branch_leak",
        r#"
int keep_branch_leak(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_eq0_nullable(s);
    if (rc != 0) {
        return -1;
    }
    return 0;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe leak when rc != 0 does not free, got diagnostics: {:?}",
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
fn unsafe_proved_true_double_free() {
    let summary = analyze(
        "release_branch_double_free",
        r#"
int release_branch_double_free(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_eq0_nullable(s);
    if (rc == 0) {
        free(s);
        return 0;
    }
    free(s);
    return -1;
}
"#,
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe double-free on release branch, got diagnostics: {:?}",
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
fn unknown_unproved_or_discarded_return_guard() {
    let untested = analyze(
        "untested_return",
        r#"
int untested_return(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_eq0_nullable(s);
    return rc;
}
"#,
    );
    assert_eq!(
        untested.status,
        AnalysisStatus::Unknown,
        "expected Unknown on untested return, got diagnostics: {:?}",
        untested.diagnostics
    );
    assert!(
        untested.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("conditional-release-result-untested")
        )),
        "expected conditional-release-result-untested diagnostic, got: {:?}",
        untested.diagnostics
    );

    let discarded = analyze(
        "discarded_return",
        r#"
void discarded_return(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return;
    }
    session_destroy_eq0_nullable(s);
}
"#,
    );
    assert_eq!(
        discarded.status,
        AnalysisStatus::Unknown,
        "expected Unknown on discarded return, got diagnostics: {:?}",
        discarded.diagnostics
    );

    let free_before_test = analyze(
        "free_before_test",
        r#"
int free_before_test(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_eq0_nullable(s);
    free(s);
    return rc;
}
"#,
    );
    assert_eq!(
        free_before_test.status,
        AnalysisStatus::Unknown,
        "expected Unknown when freeing before testing return, got diagnostics: {:?}",
        free_before_test.diagnostics
    );

    let incomparable = analyze(
        "incomparable_return",
        r#"
int incomparable_return(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_eq0_nullable(s);
    if (rc <= 0) {
        return -1;
    }
    free(s);
    return 0;
}
"#,
    );
    assert_eq!(
        incomparable.status,
        AnalysisStatus::Unknown,
        "expected Unknown on incomparable rc <= 0 guard for eq 0, got diagnostics: {:?}",
        incomparable.diagnostics
    );
}

#[test]
fn nullability_double_destroy_and_unknown_param() {
    let nullable_null = analyze(
        "nullable_null_noop",
        r#"
int nullable_null_noop(void) {
    return session_destroy_eq0_nullable(NULL);
}
"#,
    );
    assert_eq!(
        nullable_null.status,
        AnalysisStatus::Safe,
        "expected Safe NoOp for NULL under nullable, got diagnostics: {:?}",
        nullable_null.diagnostics
    );

    let nonnull_null = analyze(
        "nonnull_null_unsafe",
        r#"
int nonnull_null_unsafe(void) {
    return session_destroy_eq0_nonnull(NULL);
}
"#,
    );
    assert_eq!(
        nonnull_null.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe for NULL under nonnull, got diagnostics: {:?}",
        nonnull_null.diagnostics
    );

    let already_freed = analyze(
        "already_freed_destroy",
        r#"
int already_freed_destroy(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    free(s);
    return session_destroy_eq0_nullable(s);
}
"#,
    );
    assert_eq!(
        already_freed.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe DoubleRelease on already-released param, got diagnostics: {:?}",
        already_freed.diagnostics
    );

    let unknown_param = analyze(
        "unknown_param_destroy",
        r#"
int unknown_param_destroy(struct flb_tls_session *s) {
    int rc = session_destroy_eq0_nullable(s);
    if (rc == 0) {
        return 0;
    }
    return -1;
}
"#,
    );
    assert_eq!(
        unknown_param.status,
        AnalysisStatus::Unknown,
        "expected Unknown for unowned/unknown param, got diagnostics: {:?}",
        unknown_param.diagnostics
    );
}

#[test]
fn ge_zero_release_relation_safe_and_leak() {
    let safe = analyze(
        "ge_zero_safe",
        r#"
int ge_zero_safe(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_ge0_nullable(s);
    if (rc < 0) {
        free(s);
        return -1;
    }
    return rc;
}
"#,
    );
    assert_eq!(
        safe.status,
        AnalysisStatus::Safe,
        "expected Safe on ge 0 release + lt 0 fallback free, got diagnostics: {:?}",
        safe.diagnostics
    );

    let leak = analyze(
        "ge_zero_leak",
        r#"
int ge_zero_leak(void) {
    struct flb_tls_session *s = session_create();
    if (!s) {
        return -1;
    }
    int rc = session_destroy_ge0_nullable(s);
    if (rc < 0) {
        return -1;
    }
    return rc;
}
"#,
    );
    assert_eq!(
        leak.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe leak on lt 0 keep branch without free, got diagnostics: {:?}",
        leak.diagnostics
    );
}

/// Every analysed case's verdict and diagnostics, pinned by
/// `locks/conditional_release.verdicts.lock`.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_gap::clang_available()) {
        return;
    }
    let contracts_sha =
        verdict_lock::canonical_contracts_sha256(&[("conditional_release.qv", CONTRACTS_QV)]);
    let session = verdict_lock::replay_suite(
        "conditional_release",
        "test",
        "conditional_release",
        &contracts_sha,
        &[
            (
                "safe_proved_true_release_and_proved_false_fallback_free",
                safe_proved_true_release_and_proved_false_fallback_free as fn(),
            ),
            ("unsafe_proved_false_leak", unsafe_proved_false_leak as fn()),
            (
                "unsafe_proved_true_double_free",
                unsafe_proved_true_double_free as fn(),
            ),
            (
                "unknown_unproved_or_discarded_return_guard",
                unknown_unproved_or_discarded_return_guard as fn(),
            ),
            (
                "nullability_double_destroy_and_unknown_param",
                nullability_double_destroy_and_unknown_param as fn(),
            ),
            (
                "ge_zero_release_relation_safe_and_leak",
                ge_zero_release_relation_safe_and_leak as fn(),
            ),
        ],
    );
    session.verify_or_emit(include_str!("locks/conditional_release.verdicts.lock"));
}
