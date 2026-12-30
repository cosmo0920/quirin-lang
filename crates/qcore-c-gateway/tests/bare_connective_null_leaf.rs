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

//! Card **FQ-26** (`BARE-CONNECTIVE-NULL-LEAF-REFINEMENT`, rule 5h amended):
//! a call-free `if` connective with a null leaf refines the tested pointer on
//! each edge rule 5h's desugaring gives it, as the same test wrapped in
//! `__builtin_expect` already did.
//!
//! At the base `7990ad584`, `if (!p && n) return; if (!p) return; k_free(p);`
//! over a nullable owned `p = k_alloc(n)` reported a leak (provisional
//! `Unsafe`): the whole-condition route admitted `!p && n` as neutral and
//! kept both edges unrefined. Negative controls keep a real leak, keep the
//! neutral reading (and its leak) for a connective with no null leaf, and
//! leave an impure connective, a call-bearing one and a single null test to
//! the routes that decided them at the base.
//!
//! The fixtures use the generic `k_*` surface of
//! `fixtures/contracts/resource_kinds_generic.qv` (`k_alloc` returns a
//! nullable owned pointer, `k_free` releases a nullable one); `Safe` here is
//! `Safe` over those synthetic trusted test assumptions and promotes nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

// `__SIZE_TYPE__` keeps the `usize` contract position readable on both LP64
// Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
void *k_alloc(__SIZE_TYPE__ size); void k_free(void *p); int opaque(void);\n\
#define unlikely(x) __builtin_expect((x), 0)\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "resource_kinds_generic.qv".to_owned(),
        include_str!("fixtures/contracts/resource_kinds_generic.qv").to_owned(),
    )]))
    .expect("the fixtures load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent bare connective test: {reason}");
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

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        other => format!("{other:?}")
            .split([' ', '{'])
            .next()
            .unwrap_or("")
            .to_owned(),
    }
}

/// The status of `w`, its diagnostic keys (sorted, de-duplicated), and its
/// diagnostics with their lines in report order.
fn outcome(body: &str) -> (&'static str, Vec<String>, Vec<(usize, String)>) {
    let source = format!("{DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result).functions.get("w").expect("w analysed");
    if status == "Safe" {
        assert_eq!(function.status, AnalysisStatus::Safe);
    }
    let lines = function
        .diagnostics
        .iter()
        .map(|diagnostic| (diagnostic.line, key(&diagnostic.kind)))
        .collect::<Vec<_>>();
    let mut keys = lines.iter().map(|(_, key)| key.clone()).collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys, lines)
}

/// Every case: id, body, expected status, expected diagnostic keys.
const CASES: &[(&str, &str, &str, &[&str])] = &[
    // The follow-up's own shape: no path leaks.
    (
        "refined_01_and_null_left",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p && n) { return; } if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "refined_02_and_null_right",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (n && !p) return; if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "refined_03_and_null_comparison",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (p == 0 && n) return; if (p == 0) return; k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "refined_04_conditional_of_null_tests",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (n ? !p : p == 0) return; k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "refined_05_negated_or",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!(p != 0 || n)) return; if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    // A leaf that is a comparison of two pointers the may-alias rule does not
    // relate is neutral in the plan, beside the refining null leaf.
    (
        "refined_06_beside_a_neutral_comparison",
        "void w(__SIZE_TYPE__ n, void *q) { void *p = k_alloc(n); if (!p && p != q) return; if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    // Negative controls: a real leak is still reported.
    (
        "control_01_or_non_null_leaks",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (p || n) return; }",
        "Unsafe",
        &["leak"],
    ),
    (
        "control_02_false_edge_leaks",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p && n) return; return; }",
        "Unsafe",
        &["leak"],
    ),
    // Impure connectives never reach this route (the whole-condition route
    // refuses them and older routes decide them, unchanged by this card).
    (
        "control_03_assignment_older_route",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p && (n = 1)) return; if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "control_04_increment_older_route",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p && n++) return; if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    (
        // Admitted as neutral with no null leaf: the route declines and the
        // neutral reading (and its leak) stands.
        "control_05_no_null_leaf",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (n > 1 && n < 9) return; k_free(p); }",
        "Unsafe",
        &["leak"],
    ),
    (
        "control_06_call_bearing_refused",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p && opaque()) return; if (!p) return; k_free(p); }",
        "Unknown",
        &["unsupported:call to uncontracted function `opaque` in branch condition"],
    ),
    (
        "control_07_single_null_test",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    // Card BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS: `while`, `for`, and
    // `do`-`while` connectives with a null leaf refine their pointer on the
    // edges rule 5h's desugaring gives them.
    (
        "loop_01_while_and_null_store",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); while (p && n) { k_free(p); p = 0; } k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "loop_02_while_not_p_and_n_early_return",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); while (!p && n) { return; } if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "loop_03_for_and_null_store",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); for (__SIZE_TYPE__ i = 0; p && i < n; i++) { k_free(p); p = 0; } k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "loop_04_for_not_p_and_n_early_return",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); for (__SIZE_TYPE__ i = 0; !p && i < n; i++) { return; } if (!p) return; k_free(p); }",
        "Safe",
        &[],
    ),
    (
        "loop_05_do_while_and_null_store",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); do { k_free(p); p = 0; } while (p && n); }",
        "Safe",
        &[],
    ),
    (
        "loop_06_do_while_conditional_release_and_null_store",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); do { if (n) { k_free(p); p = 0; } } while (p && n); k_free(p); }",
        "Safe",
        &[],
    ),
    // Negative loop controls: real double-releases and leaks are never
    // weakened; indirect loop exit edges (constraint 5c) are never orphaned;
    // calls and non-null-leaf connectives stay refused/unchanged.
    (
        "loop_control_01_while_double_release",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); while (p && n) { k_free(p); } k_free(p); }",
        "Unsafe",
        &["DoubleRelease"],
    ),
    (
        "loop_control_02_while_leak",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); while (p && n) { return; } k_free(p); }",
        "Unsafe",
        &["leak"],
    ),
    (
        "loop_control_03_for_double_release",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); for (__SIZE_TYPE__ i = 0; p && i < n; i++) { k_free(p); } k_free(p); }",
        "Unsafe",
        &["DoubleRelease"],
    ),
    (
        "loop_control_04_do_while_double_release",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); do { k_free(p); } while (p && n); }",
        "Unsafe",
        &["DoubleRelease"],
    ),
    (
        "loop_control_05_while_or_non_null_retains_exit_double_release",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p) return; while (p || n) { } k_free(p); k_free(p); }",
        "Unsafe",
        &[
            "DoubleRelease",
            "unsupported:loop exit edge retained: a modeled value cannot remove it",
        ],
    ),
    (
        "loop_control_06_while_or_non_null_retains_exit_leak",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p) return; while (p || n) { } }",
        "Unsafe",
        &[
            "leak",
            "unsupported:loop exit edge retained: a modeled value cannot remove it",
        ],
    ),
    (
        "loop_control_07_while_no_null_leaf",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); while (n > 1 && n < 9) { return; } k_free(p); }",
        "Unsafe",
        &["leak"],
    ),
    (
        "loop_control_08_while_call_bearing_refused",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); while (!p && opaque()) { return; } if (!p) return; k_free(p); }",
        "Unknown",
        &["unsupported:call to uncontracted function `opaque` in loop condition"],
    ),
    (
        "loop_control_09_for_call_bearing_refused",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); for (__SIZE_TYPE__ i = 0; !p && opaque(); i++) { return; } if (!p) return; k_free(p); }",
        "Unknown",
        &["unsupported:call to uncontracted function `opaque` in for-loop condition"],
    ),
    (
        "loop_control_10_do_while_call_bearing_refused",
        "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); do { if (!p) return; } while (!p && opaque()); k_free(p); }",
        "Unknown",
        &["unsupported:call to uncontracted function `opaque` in do-while condition"],
    ),
];

/// Each case decides as pinned, and the whole set matches its verdict lock.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts_sha = verdict_lock::canonical_contracts_sha256(&[(
        "resource_kinds_generic.qv",
        include_str!("fixtures/contracts/resource_kinds_generic.qv"),
    )]);
    let mut session = verdict_lock::VerdictLockSession::new("bare_connective_null_leaf");
    for &(id, body, status, keys) in CASES {
        let full_source = format!("{DECLARATIONS}{body}\n");
        let (verdict, observed, _) = outcome(body);
        assert_eq!(verdict, status, "{id}: {body}\n{observed:?}");
        assert_eq!(observed, keys, "{id}: {body}");
        session.record(
            id,
            "w",
            "resource_kinds_generic",
            &contracts_sha,
            &full_source,
            verdict,
            observed,
        );
    }
    assert_eq!(session.len(), CASES.len());
    session.verify_or_emit(include_str!(
        "locks/bare_connective_null_leaf.verdicts.lock"
    ));
}

/// The bare connective and the same connective with its null leaf wrapped in
/// `unlikely()` (rule 5h's `__builtin_expect` reading) decide identically:
/// the same status and the same diagnostics on the same lines.
#[test]
fn the_bare_connective_decides_as_the_wrapped_one() {
    if !clang_available() {
        return;
    }
    for (wrapped, bare) in [
        (
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (unlikely(!p) && n) return; if (!p) return; k_free(p); }",
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (!p && n) return; if (!p) return; k_free(p); }",
        ),
        (
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (n && unlikely(p == 0)) return; if (!p) return; k_free(p); }",
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (n && p == 0) return; if (!p) return; k_free(p); }",
        ),
        (
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (unlikely(p != 0) || n) return; }",
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); if (p != 0 || n) return; }",
        ),
        (
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); while (unlikely(!p) && n) { return; } if (!p) return; k_free(p); }",
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); while (!p && n) { return; } if (!p) return; k_free(p); }",
        ),
        (
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); for (__SIZE_TYPE__ i = 0; unlikely(!p) && i < n; i++) { return; } if (!p) return; k_free(p); }",
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); for (__SIZE_TYPE__ i = 0; !p && i < n; i++) { return; } if (!p) return; k_free(p); }",
        ),
        (
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); do { k_free(p); p = 0; } while (unlikely(p != 0) && n); }",
            "void w(__SIZE_TYPE__ n) { void *p = k_alloc(n); do { k_free(p); p = 0; } while (p != 0 && n); }",
        ),
    ] {
        let left = outcome(wrapped);
        let right = outcome(bare);
        assert_eq!(left.0, right.0, "{wrapped}\n{left:?}\n{bare}\n{right:?}");
        assert_eq!(left.2, right.2, "{wrapped}\n{bare}");
    }
}
