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

//! Card **CUSTODY-BREAKAGE-WIDENED-NULL-GUARD**: a null guard over a binding
//! the join widened past `MAX_ALIAS_TARGETS` (8) settles tied sites on the
//! infeasible null edge instead of accusing every live site the binding may
//! hold, while staying strictly fail-closed on real leaks, double-releases,
//! untied sites, and non-null paths (never flipping `Unknown` or `Unsafe` to
//! `Safe`).
//!
//! The motivating shape is Fluent Bit's `cm_utils_variant_convert` after
//! `dafdf395f`, which added `if (!tmp) return CFL_FALSE;` before
//! `*output_value = tmp; return CFL_TRUE;`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

const DECLARATIONS: &str = "char *x_alloc(__SIZE_TYPE__ n); void x_free(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "widened_null_guard.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent widened-null-guard test: {reason}");
            false
        }
    }
}

fn analyse(body: &str, entry: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .expect("the fixture analyses");
    let summary: &LegacyProgramSummary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    };
    let row = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("missing function `{entry}`"))
        .clone();
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{source}"),
        &format!("{:?}", row.status),
        row.diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    row
}

fn arms(n: usize, otherwise: &str) -> String {
    let mut text = String::new();
    for k in 1..=n {
        text.push_str(&format!("if (i == {k}) {{ t = x_alloc({k}); }} else "));
    }
    text.push_str(&format!("{{ {otherwise}return 0; }} "));
    text
}

fn has_leak(row: &LegacyFunctionSummary) -> bool {
    row.diagnostics
        .iter()
        .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. }))
}

fn has_double_release(row: &LegacyFunctionSummary) -> bool {
    row.diagnostics
        .iter()
        .any(|d| matches!(d.kind, LegacyDiagnosticKind::DoubleRelease { .. }))
}

fn has_unknown_alias(row: &LegacyFunctionSummary, var: &str) -> bool {
    row.diagnostics.iter().any(|d| {
        matches!(
            &d.kind,
            LegacyDiagnosticKind::UnknownAlias { variable } if variable == var
        )
    })
}

#[test]
fn widened_null_guard_before_out_slot_store_is_unknown_without_leaks() {
    if !clang_available() {
        return;
    }
    for n in [9usize, 10] {
        let body = format!(
            "int f(int i, char **o) {{ char *t = 0; {} if (!t) {{ return 0; }} *o = t; return 1; }}",
            arms(n, "")
        );
        let row = analyse(&body, "f");
        assert_eq!(
            row.status,
            AnalysisStatus::Unknown,
            "n={n}: {:?}",
            row.diagnostics
        );
        assert!(
            !has_leak(&row),
            "n={n}: null guard over widened binding should not accuse tied sites: {:?}",
            row.diagnostics
        );
        assert!(
            has_unknown_alias(&row, "t"),
            "n={n}: identity refusal must stay: {:?}",
            row.diagnostics
        );
    }
}

#[test]
fn widened_null_guard_keeps_real_leak_on_non_null_edge() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int f(int i) {{ char *t = 0; {} if (!t) {{ return 0; }} return 1; }}",
        arms(9, "")
    );
    let row = analyse(&body, "f");
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{:?}", row.diagnostics);
    assert!(
        has_leak(&row),
        "non-null edge drops t and must keep its leaks: {:?}",
        row.diagnostics
    );
}

#[test]
fn widened_null_guard_keeps_non_null_leak_across_join() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int f(int i) {{ char *t = 0; {} if (!t) {{ }} return 1; }}",
        arms(9, "")
    );
    let row = analyse(&body, "f");
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{:?}", row.diagnostics);
    assert!(
        has_leak(&row),
        "established leak on non-null edge must survive join with settled null edge: {:?}",
        row.diagnostics
    );
}

#[test]
fn widened_null_guard_keeps_unrelated_live_leak_on_null_edge() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int f(int i, char **o) {{ char *z = x_alloc(1); if (!z) return 0; char *t = 0; {} if (!t) {{ return 0; }} x_free(z); *o = t; return 1; }}",
        arms(9, "x_free(z); ")
    );
    let row = analyse(&body, "f");
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{:?}", row.diagnostics);
    assert!(
        has_leak(&row),
        "unrelated live z leaked on null edge must not be settled: {:?}",
        row.diagnostics
    );
}

#[test]
fn widened_null_guard_keeps_overwritten_site_leak_on_null_edge() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int f(int i, char **o) {{ char *t = x_alloc(100); if (!t) return 0; {} if (!t) {{ return 0; }} *o = t; return 1; }}",
        arms(9, "x_free(t); ")
    );
    let row = analyse(&body, "f");
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{:?}", row.diagnostics);
    assert!(
        has_leak(&row),
        "overwritten initial allocation is untied and must keep its leak: {:?}",
        row.diagnostics
    );
}

#[test]
fn widened_null_guard_keeps_double_release_before_guard() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int f(int i, char **o) {{ char *z = x_alloc(1); if (!z) return 0; x_free(z); x_free(z); char *t = 0; {} if (!t) {{ return 0; }} *o = t; return 1; }}",
        arms(9, "")
    );
    let row = analyse(&body, "f");
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{:?}", row.diagnostics);
    assert!(
        has_double_release(&row),
        "double release before guard must stay reported: {:?}",
        row.diagnostics
    );
}

#[test]
fn widened_null_guard_keeps_double_release_on_null_edge() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int f(int i, char **o) {{ char *z = x_alloc(1); if (!z) return 0; x_free(z); char *t = 0; {} if (!t) {{ x_free(z); return 0; }} *o = t; return 1; }}",
        arms(9, "")
    );
    let row = analyse(&body, "f");
    assert_eq!(row.status, AnalysisStatus::Unsafe, "{:?}", row.diagnostics);
    assert!(
        has_double_release(&row),
        "double release of unrelated z on null edge must stay reported: {:?}",
        row.diagnostics
    );
}

#[test]
fn address_taken_widened_binding_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "void touch(char **p); int f(int i, char **o) {{ char *t = 0; touch(&t); {} if (!t) {{ return 0; }} *o = t; return 1; }}",
        arms(9, "")
    );
    let row = analyse(&body, "f");
    assert_ne!(
        row.status,
        AnalysisStatus::Safe,
        "address-taken widened binding must never be Safe: {:?}",
        row.diagnostics
    );
}

#[test]
fn decided_single_arm_null_guard_remains_safe() {
    if !clang_available() {
        return;
    }
    let body = "int f(void) { char *t = x_alloc(1); if (!t) { return 0; } x_free(t); return 1; }";
    let row = analyse(body, "f");
    assert_eq!(row.status, AnalysisStatus::Safe, "{:?}", row.diagnostics);
}

/// Every case above, replayed and pinned by
/// `locks/widened_null_guard.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "widened_null_guard",
        "subject",
        "widened_null_guard",
        &verdict_lock::canonical_contracts_sha256(&[("widened_null_guard.qv", CONTRACTS)]),
        &[
            (
                "widened_null_guard_before_out_slot_store_is_unknown_without_leaks",
                widened_null_guard_before_out_slot_store_is_unknown_without_leaks as fn(),
            ),
            (
                "widened_null_guard_keeps_real_leak_on_non_null_edge",
                widened_null_guard_keeps_real_leak_on_non_null_edge as fn(),
            ),
            (
                "widened_null_guard_keeps_non_null_leak_across_join",
                widened_null_guard_keeps_non_null_leak_across_join as fn(),
            ),
            (
                "widened_null_guard_keeps_unrelated_live_leak_on_null_edge",
                widened_null_guard_keeps_unrelated_live_leak_on_null_edge as fn(),
            ),
            (
                "widened_null_guard_keeps_overwritten_site_leak_on_null_edge",
                widened_null_guard_keeps_overwritten_site_leak_on_null_edge as fn(),
            ),
            (
                "widened_null_guard_keeps_double_release_before_guard",
                widened_null_guard_keeps_double_release_before_guard as fn(),
            ),
            (
                "widened_null_guard_keeps_double_release_on_null_edge",
                widened_null_guard_keeps_double_release_on_null_edge as fn(),
            ),
            (
                "address_taken_widened_binding_stays_fail_closed",
                address_taken_widened_binding_stays_fail_closed as fn(),
            ),
            (
                "decided_single_arm_null_guard_remains_safe",
                decided_single_arm_null_guard_remains_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/widened_null_guard.verdicts.lock"));
}
