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

//! Card **CUSTODY-BREAKAGE-OUT-PARAMETER-SINK**: per-site delivery for a
//! sanctioned out slot whose binding joins > 8 (`MAX_ALIAS_TARGETS`) mutually
//! exclusive fresh allocation branches.
//!
//! All synthetic C declarations use `__SIZE_TYPE__` (no plain `long`/`unsigned
//! long` at contract positions and no hosted headers) so they read identically
//! on LP64 Linux and LLP64 Windows.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_alloc_nonnull(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_conv(i: i32, o: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(i);\n\
           ensures normal resource_on_return(ne, 0, resource_out(o, nullable));\n\
           ensures normal resource_on_return(eq, 0, resource_borrowed(o));\n\
           ensures normal resource_return_none(); };\n\
extern fn x_conv_zero_ok(i: i32, o: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(i);\n\
           ensures normal resource_on_return(eq, 0, resource_out(o, nullable));\n\
           ensures normal resource_on_return(ne, 0, resource_borrowed(o));\n\
           ensures normal resource_return_none(); };\n\
extern fn x_conv_nonnull(i: i32, o: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(i);\n\
           ensures normal resource_on_return(ne, 0, resource_out(o, nonnull));\n\
           ensures normal resource_on_return(eq, 0, resource_borrowed(o));\n\
           ensures normal resource_return_none(); };\n\
extern fn x_conv_with_param(i: i32, p: ptr<mut, u8>, o: ptr<mut, ptr<mut, u8>>) -> i32\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(i);\n\
           ensures normal resource_borrowed(p);\n\
           ensures normal resource_on_return(ne, 0, resource_out(o, nullable));\n\
           ensures normal resource_on_return(eq, 0, resource_borrowed(o));\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);\n\
char *x_alloc_nonnull(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "widened_out_slot_delivery.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent widened-out-slot test: {reason}");
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn analyze_entry(entry: &str, body: &str) -> (AnalysisStatus, Vec<LegacyDiagnosticKind>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    let function = program(&result)
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("no row for `{entry}`"));
    let diagnostics = function
        .diagnostics
        .iter()
        .map(|d| d.kind.clone())
        .collect::<Vec<_>>();
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{source}"),
        &format!("{:?}", function.status),
        diagnostics.iter().map(|kind| format!("{kind:?}")).collect(),
    );
    (function.status, diagnostics)
}

fn if_else_arms(n: usize, alloc_fn: &str, err_ret: &str) -> String {
    let mut text = String::new();
    for k in 1..=n {
        text.push_str(&format!("if (i == {k}) {{ t = {alloc_fn}({k}); }} else "));
    }
    text.push_str(&format!("{{ return {err_ret}; }} "));
    text
}

fn switch_arms(n: usize, alloc_fn: &str, err_ret: &str) -> String {
    let mut text = String::from("switch (i) { ");
    for k in 1..=n {
        text.push_str(&format!("case {k}: t = {alloc_fn}({k}); break; "));
    }
    text.push_str(&format!("default: return {err_ret}; }} "));
    text
}

#[test]
fn positive_widened_if_else_chain_delivers_cleanly() {
    if !clang_available() {
        return;
    }
    for n in [9usize, 10, 12, 20] {
        let body = format!(
            "int x_conv(int i, char **o) {{ char *t = 0; {} *o = t; return 1; }}",
            if_else_arms(n, "x_alloc", "0")
        );
        let (status, diags) = analyze_entry("x_conv", &body);
        assert_eq!(
            status,
            AnalysisStatus::Safe,
            "{n}-arm if/else declared out-slot should be Safe; diags={diags:?}"
        );
        assert!(diags.is_empty(), "{n}-arm diags={diags:?}");
    }
}

#[test]
fn positive_widened_zero_ok_return_and_switch_deliver_cleanly() {
    if !clang_available() {
        return;
    }
    let body_zero_ok = format!(
        "int x_conv_zero_ok(int i, char **o) {{ char *t = 0; {} *o = t; return 0; }}",
        if_else_arms(10, "x_alloc", "-1")
    );
    let (status, diags) = analyze_entry("x_conv_zero_ok", &body_zero_ok);
    assert_eq!(status, AnalysisStatus::Safe, "diags={diags:?}");
    assert!(diags.is_empty());

    let body_switch = format!(
        "int x_conv_zero_ok(int i, char **o) {{ char *t = 0; {} *o = t; return 0; }}",
        switch_arms(12, "x_alloc", "-1")
    );
    let (status, diags) = analyze_entry("x_conv_zero_ok", &body_switch);
    assert_eq!(status, AnalysisStatus::Safe, "diags={diags:?}");
    assert!(diags.is_empty());
}

#[test]
fn positive_widened_nonnull_out_slot_with_nonnull_allocator() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int x_conv_nonnull(int i, char **o) {{ char *t = 0; {} *o = t; return 1; }}",
        if_else_arms(10, "x_alloc_nonnull", "0")
    );
    let (status, diags) = analyze_entry("x_conv_nonnull", &body);
    assert_eq!(status, AnalysisStatus::Safe, "diags={diags:?}");
    assert!(diags.is_empty());
}

#[test]
fn negative_nullable_allocator_rejected_for_nonnull_out_slot() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int x_conv_nonnull(int i, char **o) {{ char *t = 0; {} *o = t; return 1; }}",
        if_else_arms(10, "x_alloc", "0")
    );
    let (status, _) = analyze_entry("x_conv_nonnull", &body);
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "nullable allocator must not satisfy nonnull out slot"
    );
}

#[test]
fn negative_branch_leaks_without_storing_to_out() {
    if !clang_available() {
        return;
    }
    // Arm 1 leaks `z` beside storing `t` into `*o`: class row rejects it
    // (never Safe), and the unsanctioned fallback stays Unknown under rule 74q.
    let body_beside_store = format!(
        "int x_conv(int i, char **o) {{ char *t = 0; \
         if (i == 1) {{ char *z = x_alloc(99); if (!z) return 0; t = x_alloc(1); }} else \
         {} *o = t; return 1; }}",
        if_else_arms(9, "x_alloc", "0").replacen("if (i == 1)", "if (i == 11)", 1)
    );
    let (status, _) = analyze_entry("x_conv", &body_beside_store);
    assert_ne!(status, AnalysisStatus::Safe, "leaking arm must not be Safe");

    // Arm 1 allocates `z` and returns success without storing through `*o`:
    // rejected as Unsafe with a leak diagnostic.
    let body_off_store = format!(
        "int x_conv(int i, char **o) {{ char *t = 0; \
         if (i == 1) {{ char *z = x_alloc(99); if (!z) return 0; return 1; }} else \
         {} *o = t; return 1; }}",
        if_else_arms(9, "x_alloc", "0").replacen("if (i == 1)", "if (i == 11)", 1)
    );
    let (status, diags) = analyze_entry("x_conv", &body_off_store);
    assert_eq!(
        status,
        AnalysisStatus::Unsafe,
        "branch leaking without storing to *o must be Unsafe; diags={diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. })),
        "expected leak diagnostic, got {diags:?}"
    );
}

#[test]
fn negative_branch_overwrites_out_slot_twice() {
    if !clang_available() {
        return;
    }
    // Arm 1 writes `*o = x_alloc(1)` then overwrites `t = x_alloc(100)` which
    // overwrites `*o` at the join, leaking the first allocation.
    let body = format!(
        "int x_conv(int i, char **o) {{ char *t = 0; \
         if (i == 1) {{ t = x_alloc(1); if (!t) return 0; *o = t; t = x_alloc(100); }} else \
         {} *o = t; return 1; }}",
        if_else_arms(9, "x_alloc", "0").replacen("if (i == 1)", "if (i == 11)", 1)
    );
    let (status, _) = analyze_entry("x_conv", &body);
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "overwriting *o twice must not be Safe"
    );
}

#[test]
fn negative_branch_stores_freed_pointer() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int x_conv(int i, char **o) {{ char *t = 0; \
         if (i == 1) {{ t = x_alloc(1); x_free(t); }} else \
         {} *o = t; return 1; }}",
        if_else_arms(9, "x_alloc", "0").replacen("if (i == 1)", "if (i == 11)", 1)
    );
    let (status, _) = analyze_entry("x_conv", &body);
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "storing a freed pointer on one arm must not be Safe"
    );
}

#[test]
fn negative_branch_stores_unowned_parameter_pointer() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int x_conv_with_param(int i, char *p, char **o) {{ char *t = 0; \
         if (i == 1) {{ t = p; }} else \
         {} *o = t; return 1; }}",
        if_else_arms(9, "x_alloc", "0").replacen("if (i == 1)", "if (i == 11)", 1)
    );
    let (status, _) = analyze_entry("x_conv_with_param", &body);
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "storing an unowned borrowed parameter on one arm must not be Safe"
    );
}

#[test]
fn negative_error_path_returns_with_live_allocation() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int x_conv(int i, char **o) {{ char *t = 0; \
         if (i == 1) {{ t = x_alloc(1); if (!t) return 0; return 0; }} else \
         {} *o = t; return 1; }}",
        if_else_arms(9, "x_alloc", "0").replacen("if (i == 1)", "if (i == 11)", 1)
    );
    let (status, diags) = analyze_entry("x_conv", &body);
    assert_eq!(
        status,
        AnalysisStatus::Unsafe,
        "error return with live allocation must be Unsafe; diags={diags:?}"
    );
    assert!(
        diags
            .iter()
            .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. })),
        "expected leak diagnostic, got {diags:?}"
    );
}

#[test]
fn negative_co_live_allocations_joined_into_out_slot_rejected() {
    if !clang_available() {
        return;
    }
    // Both `a` and `b` are live simultaneously before choosing one into `t`;
    // the other always leaks.
    let body = "\
        int x_conv(int i, char **o) { \
            char *t = 0; \
            char *a = x_alloc(1); if (!a) return 0; \
            char *b = x_alloc(2); if (!b) { x_free(a); return 0; } \
            if (i == 1) { t = a; } else { t = b; } \
            *o = t; \
            return 1; \
        }";
    let (status, _) = analyze_entry("x_conv", body);
    assert_ne!(
        status,
        AnalysisStatus::Safe,
        "co-live allocations joined into *o must never be Safe"
    );
}

#[test]
fn negative_undeclared_converter_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int y_conv(int i, char **o) {{ char *t = 0; {} *o = t; return 1; }}",
        if_else_arms(10, "x_alloc", "0")
    );
    let (status, _) = analyze_entry("y_conv", &body);
    assert_eq!(
        status,
        AnalysisStatus::Unknown,
        "undeclared converter has no sanctioned out slot and must stay Unknown"
    );
}

/// Every case above, replayed and pinned by
/// `locks/widened_out_slot_delivery.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "widened_out_slot_delivery",
        "each fixture entry",
        "widened_out_slot_delivery",
        &verdict_lock::canonical_contracts_sha256(&[("widened_out_slot_delivery.qv", CONTRACTS)]),
        &[
            (
                "positive_widened_if_else_chain_delivers_cleanly",
                positive_widened_if_else_chain_delivers_cleanly as fn(),
            ),
            (
                "positive_widened_zero_ok_return_and_switch_deliver_cleanly",
                positive_widened_zero_ok_return_and_switch_deliver_cleanly as fn(),
            ),
            (
                "positive_widened_nonnull_out_slot_with_nonnull_allocator",
                positive_widened_nonnull_out_slot_with_nonnull_allocator as fn(),
            ),
            (
                "negative_nullable_allocator_rejected_for_nonnull_out_slot",
                negative_nullable_allocator_rejected_for_nonnull_out_slot as fn(),
            ),
            (
                "negative_branch_leaks_without_storing_to_out",
                negative_branch_leaks_without_storing_to_out as fn(),
            ),
            (
                "negative_branch_overwrites_out_slot_twice",
                negative_branch_overwrites_out_slot_twice as fn(),
            ),
            (
                "negative_branch_stores_freed_pointer",
                negative_branch_stores_freed_pointer as fn(),
            ),
            (
                "negative_branch_stores_unowned_parameter_pointer",
                negative_branch_stores_unowned_parameter_pointer as fn(),
            ),
            (
                "negative_error_path_returns_with_live_allocation",
                negative_error_path_returns_with_live_allocation as fn(),
            ),
            (
                "negative_co_live_allocations_joined_into_out_slot_rejected",
                negative_co_live_allocations_joined_into_out_slot_rejected as fn(),
            ),
            (
                "negative_undeclared_converter_stays_unknown",
                negative_undeclared_converter_stays_unknown as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/widened_out_slot_delivery.verdicts.lock"
    ));
}
