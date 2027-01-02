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

//! Card **W43-INDEX-TRAVERSAL-CONDITION-WRITE**: sound, narrow, fail-closed
//! admission for scalar/pointer step writes and local scalar assignments in
//! call-free controlling expressions (`while (n--)`, `while (--n > 0)`,
//! `while (*p++)`, `if ((c = *p) == ':')`).
//!
//! Fixtures use `__SIZE_TYPE__` at `usize` contract positions and avoid plain
//! `long` or `typedef enum` for LP64/LLP64 parity.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_fresh(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_len(s: ptr<const, u8>) -> usize\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(s);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe declarations: `__SIZE_TYPE__` for `usize`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
char *x_fresh(__SIZE_TYPE__ n); void x_free(void *p); \
__SIZE_TYPE__ x_len(const char *s); \
int ext_unknown(int x);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "index_traversal_condition_write.qcore".to_owned(),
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
            eprintln!("skipping Clang-dependent condition-write test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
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

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let mut keys = program(&result)
        .functions
        .get("w")
        .expect("missing function `w`")
        .diagnostics
        .iter()
        .map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
            LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
            LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
            LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
            LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
            LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::Unsupported { .. } => "unsupported".to_owned(),
            other => format!("{other:?}"),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

#[test]
fn positive_scalar_step_conditions_are_admitted() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(void) { int n = 4; while (n--) {} }",
        "void w(int n) { while (n--) {} }",
        "void w(int n) { while (--n > 0) {} }",
        "void w(__SIZE_TYPE__ n) { while (n-- > 0) {} }",
    ] {
        let (status, diags) = outcome(body);
        assert_eq!(status, "Safe", "{body}: diags={diags:?}");
        assert!(diags.is_empty(), "{body}: diags={diags:?}");
    }
}

#[test]
fn positive_unbound_pointer_deref_step_conditions_are_admitted() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(char *s) { char *p = s; while (*p++) {} }",
        "void w(const char *s) { const char *p = s; while (*p++ != '\\0') {} }",
        "void w(char *s) { char *p = s; while (*(p++)) {} }",
        "void w(char *s) { char *p = s; if (p && *p++) {} }",
        "void w(char *s, int n) { char *p = s; while (n-- > 0 && *p++ != '\\0') {} }",
        "void w(void) { char *p = x_fresh(8); char *q = p; while (*q++) {} x_free(p); }",
    ] {
        let (status, diags) = outcome(body);
        assert_eq!(status, "Safe", "{body}: diags={diags:?}");
        assert!(diags.is_empty(), "{body}: diags={diags:?}");
    }
}

#[test]
fn positive_local_scalar_assignment_conditions_are_admitted() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(char *s) { char *p = s; char c; if ((c = *p) == ':') {} }",
        "void w(char *s) { char *p = s; int c; while ((c = *p++) != '\\0') {} }",
        "void w(char *s) { char *p = s; char c; if (p && (c = *p) == ':') {} }",
    ] {
        let (status, diags) = outcome(body);
        assert_eq!(status, "Safe", "{body}: diags={diags:?}");
        assert!(diags.is_empty(), "{body}: diags={diags:?}");
    }
}

#[test]
fn negative_tracked_owned_pointer_step_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(void) { char *p = x_fresh(8); while (*p++) {} x_free(p); }",
        "void w(void) { char *p = x_fresh(8); while (*p++) {} }",
    ] {
        let (status, diags) = outcome(body);
        assert_eq!(status, "Unknown", "{body}: diags={diags:?}");
        assert!(
            diags.iter().any(|d| d == "unknown_alias:p"),
            "{body}: expected unknown_alias:p, got {diags:?}"
        );
    }
}

#[test]
fn negative_freed_pointer_deref_is_caught() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(void) { char *p = x_fresh(8); char *q = p; x_free(p); while (*q++) {} }",
        "void w(void) { char *p = x_fresh(8); x_free(p); while (*p++) {} }",
        "void w(void) { char *p = x_fresh(8); x_free(p); char c; if ((c = *p) == ':') {} }",
    ] {
        let (status, diags) = outcome(body);
        assert_eq!(status, "Unsafe", "{body}: diags={diags:?}");
        assert!(
            diags.iter().any(|d| d == "use_after_release"),
            "{body}: expected use_after_release, got {diags:?}"
        );
    }
}

#[test]
fn negative_untyped_non_scalar_and_unsequenced_refuse_fail_closed() {
    if !clang_available() {
        return;
    }
    for body in [
        // Double pointer (not single-level scalar pointer)
        "void w(char **pp) { while (*pp++) {} }",
        // Pointer assignment (not local scalar)
        "void w(char *p) { char *q; if ((q = p) != 0) {} }",
        // Pointer step without deref (pointer-valued condition)
        "void w(char *s) { char *p = s; while (p++) {} }",
        // Unsequenced read/write of stepped pointer
        "void w(char *s) { char *p = s; while (*p++ == *p) {} }",
        // Protected formal stepped in condition
        "void w(char *p) { while (*p++) {} x_free(p); }",
    ] {
        let (status, diags) = outcome(body);
        assert_ne!(status, "Safe", "{body}: must not be Safe, got {diags:?}");
    }
}

#[test]
fn negative_call_in_condition_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for body in [
        "void w(char *s) { char *p = s; while (ext_unknown(*p++)) {} }",
        "void w(char *s) { char *p = s; while (*p++ && ext_unknown(1)) {} }",
        "void w(char *s) { char *p = s; while (x_len(p++) > 0) {} }",
    ] {
        let (status, diags) = outcome(body);
        assert_eq!(status, "Unknown", "{body}: diags={diags:?}");
    }
}

/// Every case above, replayed and pinned by
/// `locks/index_traversal_condition_write.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "index_traversal_condition_write",
        "w",
        "index_traversal_condition_write",
        &verdict_lock::canonical_contracts_sha256(&[(
            "index_traversal_condition_write.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "positive_scalar_step_conditions_are_admitted",
                positive_scalar_step_conditions_are_admitted as fn(),
            ),
            (
                "positive_unbound_pointer_deref_step_conditions_are_admitted",
                positive_unbound_pointer_deref_step_conditions_are_admitted as fn(),
            ),
            (
                "positive_local_scalar_assignment_conditions_are_admitted",
                positive_local_scalar_assignment_conditions_are_admitted as fn(),
            ),
            (
                "negative_tracked_owned_pointer_step_refuses_fail_closed",
                negative_tracked_owned_pointer_step_refuses_fail_closed as fn(),
            ),
            (
                "negative_freed_pointer_deref_is_caught",
                negative_freed_pointer_deref_is_caught as fn(),
            ),
            (
                "negative_untyped_non_scalar_and_unsequenced_refuse_fail_closed",
                negative_untyped_non_scalar_and_unsequenced_refuse_fail_closed as fn(),
            ),
            (
                "negative_call_in_condition_refuses_fail_closed",
                negative_call_in_condition_refuses_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/index_traversal_condition_write.verdicts.lock"
    ));
}
