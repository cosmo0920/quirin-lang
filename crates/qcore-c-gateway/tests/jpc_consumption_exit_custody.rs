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

//! Card `JPC-CONSUMPTION-ONLY-IN-EXIT-CUSTODY`:
//! exercises cyclic-derived joined-provenance consumption at both exit-custody
//! observers (`site_disposition`, `observe_residual`, `report_leaks`) and
//! in-body release/transfer consumers (`joined_provenance::release_site` +
//! `finish_release` and `refused_test::settle_absent_edge`), together with
//! negative fail-closed controls (matching `QCore.JpcConsumptionExitCustody`).
//!
//! - Positive controls (sound consumption on cyclic CFGs, retaining `Unknown`):
//!   1. Off-cycle conditional lookup-or-acquire across a trailing loop settles
//!      `SiteDisposition::Released` (no `Mixed`, no `Leak`) while keeping
//!      `AnalysisStatus::Unknown`, `UnknownAlias`, and `ExitCustody::Unknown`.
//!   2. In-body conditional release BEFORE a loop settles `RELEASED` inside
//!      the worklist and propagates the settled disposition across the loop to
//!      exit custody.
//!   3. In-body refused null-test absent edge after a loop consumes
//!      cyclic-derived provenance via `refused_test::settle_absent_edge` so
//!      the null-return branch avoids a spurious `Leak` while retaining
//!      `AnalysisStatus::Unknown`.
//!   4. A cyclic helper whose conditional release settles still retains
//!      `UnknownAlias` and does not promote W4 summary inference to `Safe` for
//!      its caller.
//! - Negative fail-closed controls:
//!   5. On-cycle conditional acquisition inside a loop derives no provenance
//!   fact (`acyclic_sites` excludes it) and refuses settlement.
//!   6. Overwriting the aliased local inside the loop drops the cyclic-derived
//!   fact, leaving `SiteDisposition::Mixed` at exit.
//!   7. Omitting the release leaves `SiteDisposition::Live` and a `Leak`
//!   diagnostic.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, no system `#include`, no pinned line
//! numbers). Contracts are synthetic trusted test assumptions, not library
//! facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, ExitCustody, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, SiteDisposition, UnrestrictedLegacyResult,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
extern void *external;
void *q_maybe_alloc(void);
void q_free(void *p);
";

const RESOURCE_CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_maybe_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn load_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "synthetic/jpc_consumption_exit_custody.qv".to_owned(),
        RESOURCE_CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("JPC-CONSUMPTION-ONLY-IN-EXIT-CUSTODY contracts must load cleanly")
}

fn analyze(name: &str, body: &str) -> (UnrestrictedLegacyResult, LegacyFunctionSummary) {
    let contracts = load_contracts();
    let source = format!("{DECLARATIONS}\n{body}\n");
    let unit = C11TranslationUnit {
        source: &source,
        ..Default::default()
    };
    let result =
        verdict_lock::analyze_recorded_c11(&unit, name, &contracts, &format!("entry: {name}"))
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
    (result, summary)
}

#[test]
fn cyclic_exit_custody_settles_off_cycle_release_and_retains_unknown() {
    let (result, summary) = analyze(
        "cyclic_exit_settle",
        r#"
void cyclic_exit_settle(int flag) {
    void *p = external;
    if (!p) {
        p = q_maybe_alloc();
        if (!p) return;
    }
    while (flag) {
        flag = 0;
    }
    q_free(p);
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "settled conditional release must not promote Unknown to Safe"
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "expected Unknown status with retained UnknownAlias, got {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UnknownAlias { .. })),
        "UnknownAlias refusal must be retained: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "settled conditional release must not emit a spurious Leak: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Released),
        "expected Released site disposition at exit: {:?}",
        summary.exits
    );
    assert!(
        !summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Mixed),
        "settled release must clear Mixed disposition: {:?}",
        summary.exits
    );
    assert!(
        summary
            .exits
            .iter()
            .filter(|exit| {
                exit.sites
                    .iter()
                    .any(|site| site.disposition == SiteDisposition::Released)
            })
            .all(|exit| exit.custody == ExitCustody::Unknown),
        "exit carrying a refused UnknownAlias must keep ExitCustody::Unknown: {:?}",
        summary.exits
    );
}

#[test]
fn cyclic_in_body_release_before_loop_flows_settled_disposition_to_exit() {
    let (result, summary) = analyze(
        "cyclic_in_body_release_before_loop",
        r#"
void cyclic_in_body_release_before_loop(int flag) {
    void *p = external;
    if (!p) {
        p = q_maybe_alloc();
        if (!p) return;
    }
    q_free(p);
    while (flag) {
        flag = 0;
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "in-body conditional release before loop must not certify Safe"
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "expected Unknown status, got {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UnknownAlias { .. })),
        "UnknownAlias refusal must be retained: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "in-body settled release must not emit a spurious Leak: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Released),
        "settled Released disposition must survive the subsequent loop to exit: {:?}",
        summary.exits
    );
    assert!(
        !summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Mixed),
        "settled release must not leave Mixed at exit: {:?}",
        summary.exits
    );
}

#[test]
fn cyclic_in_body_refused_null_test_settles_absent_edge_without_false_leak() {
    let (result, summary) = analyze(
        "cyclic_refused_null_test_absent_edge",
        r#"
void cyclic_refused_null_test_absent_edge(int flag) {
    void *p = external;
    if (!p) {
        p = q_maybe_alloc();
    }
    while (flag) {
        flag = 0;
    }
    if (!p) {
        return;
    }
    q_free(p);
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "refused null test in cyclic CFG must not certify Safe"
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "absent-edge settlement must retain Unknown rather than accusing a false Leak: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UnknownAlias { .. })),
        "UnknownAlias refusal must be retained: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "refused-test absent-edge settlement must prevent a spurious Leak: {:?}",
        summary.diagnostics
    );
    assert!(
        summary.exits.iter().any(|exit| exit.sites.is_empty()),
        "settled `if (!p) return;` absent edge must leave no residual site: {:?}",
        summary.exits
    );
    assert!(
        !summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Live),
        "neither exit should leave a Live leak site: {:?}",
        summary.exits
    );
    assert!(
        summary
            .exits
            .iter()
            .all(|exit| exit.custody == ExitCustody::Unknown),
        "all exits must retain fail-closed ExitCustody::Unknown: {:?}",
        summary.exits
    );
}

#[test]
fn cyclic_settled_release_does_not_promote_w4_summary_for_caller() {
    let (result, summary) = analyze(
        "caller_of_cyclic_helper",
        r#"
static void cyclic_helper(int flag) {
    void *p = external;
    if (!p) {
        p = q_maybe_alloc();
        if (!p) return;
    }
    while (flag) {
        flag = 0;
    }
    q_free(p);
}

void caller_of_cyclic_helper(int flag) {
    cyclic_helper(flag);
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "a cyclic helper retaining UnknownAlias must not yield a Safe W4 summary for its caller"
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "caller must remain non-Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn negative_on_cycle_acquisition_refuses_settlement_and_stays_fail_closed() {
    let (result, summary) = analyze(
        "on_cycle_acquisition_refuses",
        r#"
void on_cycle_acquisition_refuses(int flag) {
    void *p = external;
    while (flag) {
        flag = 0;
        if (!p) {
            p = q_maybe_alloc();
            if (!p) return;
        }
    }
    q_free(p);
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "on-cycle conditional acquisition must remain non-Safe"
    );
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "on-cycle acquisition must not certify Safe: {:?}",
        summary.diagnostics
    );
    assert!(
        !summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Released),
        "on-cycle site must not settle to Released: {:?}",
        summary.exits
    );
}

#[test]
fn negative_loop_overwrite_forgets_provenance_and_leaves_mixed() {
    let (result, summary) = analyze(
        "loop_overwrite_leaves_mixed",
        r#"
void loop_overwrite_leaves_mixed(int flag) {
    void *p = external;
    if (!p) {
        p = q_maybe_alloc();
        if (!p) return;
    }
    while (flag) {
        p = external;
        flag = 0;
    }
    q_free(p);
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "loop overwrite must remain non-Safe"
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "loop overwrite must stay Unknown: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Mixed),
        "overwritten alias must fail NotNamedByFacts and leave Mixed: {:?}",
        summary.exits
    );
    assert!(
        !summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Released),
        "overwritten alias must not settle to Released: {:?}",
        summary.exits
    );
}

#[test]
fn negative_unreleased_off_cycle_acquisition_in_cyclic_cfg_stays_live_leak() {
    let (result, summary) = analyze(
        "cyclic_unreleased_leak",
        r#"
void cyclic_unreleased_leak(int flag) {
    void *p = external;
    if (!p) {
        p = q_maybe_alloc();
        if (!p) return;
    }
    while (flag) {
        flag = 0;
    }
}
"#,
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "unreleased off-cycle acquisition must not certify Safe"
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "unreleased off-cycle acquisition must report Leak: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .exits
            .iter()
            .flat_map(|exit| &exit.sites)
            .any(|site| site.disposition == SiteDisposition::Live),
        "unreleased site must remain Live at exit: {:?}",
        summary.exits
    );
}

/// Every case above, replayed and pinned by
/// `locks/jpc_consumption_exit_custody.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "jpc_consumption_exit_custody",
        "per-case",
        "jpc_consumption_exit_custody",
        &verdict_lock::canonical_contracts_sha256(&[(
            "synthetic/jpc_consumption_exit_custody.qv",
            RESOURCE_CONTRACTS_TEXT,
        )]),
        &[
            (
                "cyclic_exit_custody_settles_off_cycle_release_and_retains_unknown",
                cyclic_exit_custody_settles_off_cycle_release_and_retains_unknown as fn(),
            ),
            (
                "cyclic_in_body_release_before_loop_flows_settled_disposition_to_exit",
                cyclic_in_body_release_before_loop_flows_settled_disposition_to_exit as fn(),
            ),
            (
                "cyclic_in_body_refused_null_test_settles_absent_edge_without_false_leak",
                cyclic_in_body_refused_null_test_settles_absent_edge_without_false_leak as fn(),
            ),
            (
                "cyclic_settled_release_does_not_promote_w4_summary_for_caller",
                cyclic_settled_release_does_not_promote_w4_summary_for_caller as fn(),
            ),
            (
                "negative_on_cycle_acquisition_refuses_settlement_and_stays_fail_closed",
                negative_on_cycle_acquisition_refuses_settlement_and_stays_fail_closed as fn(),
            ),
            (
                "negative_loop_overwrite_forgets_provenance_and_leaves_mixed",
                negative_loop_overwrite_forgets_provenance_and_leaves_mixed as fn(),
            ),
            (
                "negative_unreleased_off_cycle_acquisition_in_cyclic_cfg_stays_live_leak",
                negative_unreleased_off_cycle_acquisition_in_cyclic_cfg_stays_live_leak as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/jpc_consumption_exit_custody.verdicts.lock"
    ));
}
