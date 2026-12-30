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

//! Card **REFUSED-HAND-ON-WIDENED-BINDING**: rule 5l's refused hand-on
//! (`legacy_refused_operands::handed_sites` and `withdraw_refused_call`)
//! withdraws leak accusations for a widened (`unknown`) binding outside
//! rule 74q's unsanctioned out-slot store as well.
//!
//! When the state join widens a binding past `MAX_ALIAS_TARGETS` (eight) sites,
//! it clears `targets` and sets `unknown = true`. Handing that widened binding
//! to a refused uncontracted call, refused member store, refused return, or
//! refused B08 owner store may have stored, released or published the live
//! identity, so the exit must withdraw its leak accusation (`Unsafe` ->
//! `Unknown`, never `Safe`).
//!
//! Negative controls verify that:
//! - a leak acquired *after* the refused hand-on stays `Unsafe`,
//! - a double release before the refused hand-on stays `Unsafe`,
//! - a refused statement that does *not* hand on the widened binding keeps
//!   the leak (`Unsafe`), and
//! - a refused hand-on of a *known* (non-widened) binding does not withdraw
//!   an unrelated live object's leak (`Unsafe`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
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
extern fn bu_get(p: ptr<mut, u8>) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(p);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
char *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);\n\
void *bu_get(void *p);\n\
void unknown_sink(void *p);\n\
struct holder { void *slot; };\n";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "refused_hand_on_widened_binding.qv".to_owned(),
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
            eprintln!("skipping Clang-dependent refused-hand-on test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> (AnalysisStatus, Vec<LegacyDiagnosticKind>) {
    let source = format!("{DECLARATIONS}\n{body}");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("valid fixture rejected: {error:?}\n{source}"));
    let summary: &LegacyProgramSummary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    };
    let result = &summary.functions["subject"];
    verdict_lock::record_running_case(
        &source,
        &format!("{:?}", result.status),
        result
            .diagnostics
            .iter()
            .map(|diagnostic| format!("{:?}", diagnostic.kind))
            .collect(),
    );
    (
        result.status,
        result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    )
}

/// `n` arms, each assigning a fresh `x_alloc` result to `t`; the last arm
/// returns 0 with `t` untouched. With `n >= 9`, the join widens `t` past
/// `MAX_ALIAS_TARGETS` (8), clearing `targets` and setting `unknown = true`.
fn arms(n: usize) -> String {
    let mut text = String::new();
    for k in 1..=n {
        text.push_str(&format!("if (i == {k}) {{ t = x_alloc({k}); }} else "));
    }
    text.push_str("{ return 0; } ");
    text
}

fn leaks(diagnostics: &[LegacyDiagnosticKind]) -> usize {
    diagnostics
        .iter()
        .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
        .count()
}

#[test]
fn widened_binding_handed_to_refused_uncontracted_call_is_unknown() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int subject(int i) {{ char *t = 0; {} unknown_sink(t); return 1; }}",
        arms(9)
    );
    let (status, diagnostics) = analyze(&body);
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert_eq!(leaks(&diagnostics), 0, "{diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Unsupported { .. })),
        "expected refusal diagnostic, got {diagnostics:?}"
    );
}

#[test]
fn widened_binding_handed_to_refused_member_store_is_unknown() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int subject(int i, struct holder *h) {{ char *t = 0; {} h->slot = (void *) t; return 1; }}",
        arms(9)
    );
    let (status, diagnostics) = analyze(&body);
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert_eq!(leaks(&diagnostics), 0, "{diagnostics:?}");
    assert!(
        diagnostics.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::Unsupported { .. } | LegacyDiagnosticKind::UnknownAlias { .. }
        )),
        "expected refusal diagnostic, got {diagnostics:?}"
    );
}

#[test]
fn widened_binding_handed_to_refused_cast_return_is_unknown() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "__SIZE_TYPE__ subject(int i) {{ char *t = 0; {} return (__SIZE_TYPE__) t; }}",
        arms(9)
    );
    let (status, diagnostics) = analyze(&body);
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert_eq!(leaks(&diagnostics), 0, "{diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Unsupported { .. })),
        "expected refusal diagnostic, got {diagnostics:?}"
    );
}

#[test]
fn widened_binding_handed_to_refused_b08_owner_store_is_unknown() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int subject(int i, void *ctx) {{ char *t = 0; struct holder *h = (struct holder *) bu_get(ctx); {} h->slot = t; return 1; }}",
        arms(9)
    );
    let (status, diagnostics) = analyze(&body);
    assert_eq!(status, AnalysisStatus::Unknown, "{diagnostics:?}");
    assert_eq!(leaks(&diagnostics), 0, "{diagnostics:?}");
    assert!(
        diagnostics.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::UnknownAlias { .. } | LegacyDiagnosticKind::Unsupported { .. }
        )),
        "expected refusal diagnostic, got {diagnostics:?}"
    );
}

#[test]
fn leak_acquired_after_refused_hand_on_of_widened_binding_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int subject(int i) {{ char *t = 0; {} unknown_sink(t); char *after = x_alloc(99); (void) after; return 1; }}",
        arms(9)
    );
    let (status, diagnostics) = analyze(&body);
    assert_eq!(status, AnalysisStatus::Unsafe, "{diagnostics:?}");
    assert!(leaks(&diagnostics) >= 1, "{diagnostics:?}");
}

#[test]
fn double_release_before_refused_hand_on_of_widened_binding_stays_unsafe() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int subject(int i) {{ char *z = x_alloc(100); x_free(z); x_free(z); char *t = 0; {} unknown_sink(t); return 1; }}",
        arms(9)
    );
    let (status, diagnostics) = analyze(&body);
    assert_eq!(status, AnalysisStatus::Unsafe, "{diagnostics:?}");
    assert!(
        diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::DoubleRelease { .. })),
        "expected DoubleRelease, got {diagnostics:?}"
    );
}

#[test]
fn widened_binding_not_handed_to_refused_statement_keeps_leak() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "int subject(int i) {{ char *t = 0; {} unknown_sink(0); return 1; }}",
        arms(9)
    );
    let (status, diagnostics) = analyze(&body);
    assert_eq!(status, AnalysisStatus::Unsafe, "{diagnostics:?}");
    assert!(leaks(&diagnostics) >= 1, "{diagnostics:?}");
}

#[test]
fn known_binding_handed_to_refused_call_keeps_other_live_leak() {
    if !clang_available() {
        return;
    }
    // 4 arms stays below MAX_ALIAS_TARGETS (8), so `t` is known, not widened:
    // handing `t` to `unknown_sink` withdraws only `t`'s targets, not `other`.
    let body = format!(
        "int subject(int i) {{ char *other = x_alloc(100); (void) other; char *t = 0; {} unknown_sink(t); return 1; }}",
        arms(4)
    );
    let (status, diagnostics) = analyze(&body);
    assert_eq!(status, AnalysisStatus::Unsafe, "{diagnostics:?}");
    assert!(leaks(&diagnostics) >= 1, "{diagnostics:?}");
}

/// Every case above, replayed and pinned by
/// `locks/refused_hand_on_widened_binding.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "refused_hand_on_widened_binding",
        "subject",
        "refused_hand_on_widened_binding",
        &verdict_lock::canonical_contracts_sha256(&[(
            "refused_hand_on_widened_binding.qv",
            CONTRACTS,
        )]),
        &[
            (
                "widened_binding_handed_to_refused_uncontracted_call_is_unknown",
                widened_binding_handed_to_refused_uncontracted_call_is_unknown as fn(),
            ),
            (
                "widened_binding_handed_to_refused_member_store_is_unknown",
                widened_binding_handed_to_refused_member_store_is_unknown as fn(),
            ),
            (
                "widened_binding_handed_to_refused_cast_return_is_unknown",
                widened_binding_handed_to_refused_cast_return_is_unknown as fn(),
            ),
            (
                "widened_binding_handed_to_refused_b08_owner_store_is_unknown",
                widened_binding_handed_to_refused_b08_owner_store_is_unknown as fn(),
            ),
            (
                "leak_acquired_after_refused_hand_on_of_widened_binding_stays_unsafe",
                leak_acquired_after_refused_hand_on_of_widened_binding_stays_unsafe as fn(),
            ),
            (
                "double_release_before_refused_hand_on_of_widened_binding_stays_unsafe",
                double_release_before_refused_hand_on_of_widened_binding_stays_unsafe as fn(),
            ),
            (
                "widened_binding_not_handed_to_refused_statement_keeps_leak",
                widened_binding_not_handed_to_refused_statement_keeps_leak as fn(),
            ),
            (
                "known_binding_handed_to_refused_call_keeps_other_live_leak",
                known_binding_handed_to_refused_call_keeps_other_live_leak as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/refused_hand_on_widened_binding.verdicts.lock"
    ));
}
