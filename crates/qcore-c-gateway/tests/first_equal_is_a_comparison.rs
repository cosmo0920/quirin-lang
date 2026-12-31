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

//! Card W44-FIRST-EQUAL-IS-A-COMPARISON — `Parser::classify_simple_base` reads
//! only the first top-level simple assignment `=`, ignoring comparison
//! operators (`==`, `!=`, `<=`, `>=`), compound assignments, and tokens inside
//! `(...)`, `[...]`, `{...}`, so statements without a top-level simple
//! assignment reach the call and expression routes while real assignments,
//! compound assignments, and malformed/nested assignments stay sound and
//! fail-closed.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nullable); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_pair(p: ptr<mut, u8>, flag: i32) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_borrowed(flag);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_record() -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_return_owned(nonnull); };\n\
extern fn x_record_free(r: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(r, nonnull);\n\
           ensures normal resource_return_none(); };\n\
extern fn x_choose(flag: i32) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(flag);\n\
           ensures normal resource_return_owned(nullable); };";

// LLP64-safe declarations: `__SIZE_TYPE__` spells `size_t` identically on LP64 and LLP64.
const DECLARATIONS: &str = "\
void *x_alloc(__SIZE_TYPE__ n); \
void x_free(void *p); \
void x_pair(void *p, int flag); \
struct x_rec { char *a; int count; }; \
struct x_rec *x_record(void); \
void x_record_free(struct x_rec *r); \
char *x_choose(int flag); \
void y_unknown(void *p, int flag);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "first_equal_is_a_comparison.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent first-equal-is-a-comparison test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS}\n{body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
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
            LegacyDiagnosticKind::KindMismatchedRelease { .. } => "invalid_release".to_owned(),
            LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_release".to_owned(),
            LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
            LegacyDiagnosticKind::Unsupported { description } => {
                format!("unsupported:{description}")
            }
            LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
        })
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    verdict_lock::record_running_case(&format!("{DECLARATIONS}\n{body}"), status, keys.clone());
    (status, keys)
}

#[test]
fn comparison_arguments_reach_contracted_call_route() {
    if !clang_available() {
        return;
    }
    for op in ["==", "!=", "<=", ">="] {
        let body = format!("void w(void *a) {{ int i = 0; x_pair(a, i {op} 0); }}");
        let (status, keys) = outcome(&body);
        assert_eq!(
            status, "Safe",
            "x_pair(a, i {op} 0) should reach the call route and certify Safe; got {keys:?}"
        );
        assert!(
            keys.is_empty(),
            "unexpected diagnostics for `{op}`: {keys:?}"
        );
    }
}

#[test]
fn comparison_arguments_reach_uncontracted_call_route_not_indirect_access() {
    if !clang_available() {
        return;
    }
    for op in ["==", "!=", "<=", ">="] {
        let body = format!("void w(void *a) {{ int i = 0; y_unknown(a, i {op} 0); }}");
        let (status, keys) = outcome(&body);
        assert_eq!(status, "Unknown");
        assert!(
            keys.iter()
                .any(|k| k.contains("call to uncontracted function `y_unknown`")),
            "y_unknown(a, i {op} 0) should report uncontracted call, not indirect access; got {keys:?}"
        );
        assert!(
            !keys.iter().any(|k| k.contains("indirect memory access")),
            "y_unknown(a, i {op} 0) must not hit indirect-access gate; got {keys:?}"
        );
    }
}

#[test]
fn sizeof_comparison_reaches_sizeof_route_not_indirect_access() {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome("void w(int x, int y) { (void) sizeof(x == y); }");
    assert_eq!(
        status, "Safe",
        "unevaluated `(void) sizeof(x == y);` should reach the expression/sizeof route and certify Safe; got {keys:?}"
    );
    assert!(keys.is_empty());
}

#[test]
fn top_level_assignment_with_comparison_rhs_still_classifies_as_assignment() {
    if !clang_available() {
        return;
    }
    let (status, keys) = outcome("void w(int a, int b) { int x = 0; x = (a == b); (void) x; }");
    assert_eq!(
        status, "Safe",
        "x = (a == b) should remain Safe; got {keys:?}"
    );
    assert!(keys.is_empty());

    let (status2, keys2) = outcome(
        "void w(int b, int c) {\n\
         struct x_rec *p = x_record();\n\
         p->a = x_choose(b == c);\n\
         x_free(p->a);\n\
         x_record_free(p);\n\
         }",
    );
    assert_eq!(
        status2, "Safe",
        "p->a = x_choose(b == c) should keep its top-level assignment destination; got {keys2:?}"
    );
    assert!(keys2.is_empty());
}

#[test]
fn compound_and_nested_assignments_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    // Pointer compound assignment must never be erased to NoOp (which would
    // falsely certify `Safe`); here it lowers via pointer-step and flags the
    // interior-pointer release as Unsafe.
    let (status_ptr, keys_ptr) = outcome(
        "void w(void) {\n\
         char *p = x_alloc(8);\n\
         p += 1;\n\
         x_free(p);\n\
         }",
    );
    assert_ne!(
        status_ptr, "Safe",
        "pointer compound assignment `p += 1` must never certify Safe; got {keys_ptr:?}"
    );
    assert!(
        keys_ptr.iter().any(|k| k == "invalid_release"),
        "expected invalid_release on interior pointer; got {keys_ptr:?}"
    );

    // Nested pointer assignment inside a contracted call must fail-closed
    // (never silently dropped).
    let (status_nested_local, keys_nested_local) = outcome(
        "void w(void) {\n\
         void *p = x_alloc(8);\n\
         void *q = 0;\n\
         x_pair(p = q, 1);\n\
         x_free(p);\n\
         }",
    );
    assert_eq!(
        status_nested_local, "Unknown",
        "nested pointer assignment `x_pair(p = q, 1)` must fail-closed; got {keys_nested_local:?}"
    );

    // Nested assignment mutating a protected formal keeps FORMAL_MUTATION_REFUSAL.
    let (status_nested_formal, keys_nested_formal) = outcome(
        "void w(void *a) {\n\
         x_pair(a = 0, 1);\n\
         }",
    );
    assert_eq!(
        status_nested_formal, "Unknown",
        "nested assignment mutating formal `x_pair(a = 0, 1)` must fail-closed; got {keys_nested_formal:?}"
    );

    // Parenthesized pointer assignment must fail-closed (never NoOp).
    let (status_paren_assign, keys_paren_assign) = outcome(
        "void w(void) {\n\
         void *p = x_alloc(8);\n\
         void *q = 0;\n\
         (p = q);\n\
         x_free(p);\n\
         }",
    );
    assert_eq!(
        status_paren_assign, "Unknown",
        "parenthesized assignment `(p = q);` must fail-closed; got {keys_paren_assign:?}"
    );

    // Scalar compound assignment must still forget its old scalar value (so branch stays reachable).
    let (status_scalar_compound, keys_scalar_compound) = outcome(
        "void w(void) {\n\
         void *p = x_alloc(8);\n\
         int n = 0;\n\
         n += 1;\n\
         if (n) { x_free(p); }\n\
         }",
    );
    assert_ne!(
        status_scalar_compound, "Safe",
        "scalar `n += 1` must forget `n == 0` so `if (n)` is not dropped; got {keys_scalar_compound:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/first_equal_is_a_comparison.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "first_equal_is_a_comparison",
        "w",
        "first_equal_is_a_comparison",
        &verdict_lock::canonical_contracts_sha256(&[("first_equal_is_a_comparison.qv", CONTRACTS)]),
        &[
            (
                "comparison_arguments_reach_contracted_call_route",
                comparison_arguments_reach_contracted_call_route as fn(),
            ),
            (
                "comparison_arguments_reach_uncontracted_call_route_not_indirect_access",
                comparison_arguments_reach_uncontracted_call_route_not_indirect_access as fn(),
            ),
            (
                "sizeof_comparison_reaches_sizeof_route_not_indirect_access",
                sizeof_comparison_reaches_sizeof_route_not_indirect_access as fn(),
            ),
            (
                "top_level_assignment_with_comparison_rhs_still_classifies_as_assignment",
                top_level_assignment_with_comparison_rhs_still_classifies_as_assignment as fn(),
            ),
            (
                "compound_and_nested_assignments_stay_fail_closed",
                compound_and_nested_assignments_stay_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/first_equal_is_a_comparison.verdicts.lock"
    ));
}
