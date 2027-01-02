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

//! Card `RETURN-POSITION-ESCAPE-UNREACHABLE`:
//! fail-closed conformance controls for the return-position escape backstop
//! (`EscapeIfOwned` vs `NoOp` on pointer-valued F4 access chains) and
//! return-position custody refusals.
//!
//! Negative fail-closed controls:
//! 1. Returning a released pointer (`q_alloc` + `q_free` + `return p`)
//!    diagnoses `CustodyConflict` (`Unsafe`, never `Safe`).
//! 2. Returning a second live allocation (`return b`) while leaking the first
//!    (`a`) diagnoses `Leak` (`Unsafe`, never `Safe`).
//! 3. Returning an uncontracted call result (`return uncontracted_get()`) while
//!    holding a live allocation stays non-`Safe`.
//! 4. Returning a pointer-arithmetic offset (`return p + 1`) over a live
//!    allocation refuses via `OffsetReturn` and stays non-`Safe`.
//! 5. Returning an interior field address (`return &node->next`) over a live
//!    allocation refuses the return expression and stays non-`Safe`.
//! 6. Returning an untracked F4 pointer chain (`return view->head->next`,
//!    exercising the `RETURN-POSITION-ESCAPE-UNREACHABLE` backstop arm) while
//!    holding a live local allocation leaks the local allocation (never `Safe`).
//!
//! Positive controls:
//! 7. Returning a live owned allocation directly (`q_alloc` + null check +
//!    `return p`) certifies `AnalysisStatus::Safe` and passes
//!    `check_legacy_safety_certificate`.
//! 8. Releasing a first allocation and returning a second live allocation
//!    certifies `AnalysisStatus::Safe` and passes
//!    `check_legacy_safety_certificate`.
//! 9. Returning an untracked F4 pointer chain (`return view->head->next`) with
//!    no live local obligations certifies `AnalysisStatus::Safe` and passes
//!    `check_legacy_safety_certificate`.
//!
//! Lean parity: `QCore.ReturnPositionEscapeUnreachable`
//! (`proof/AuditReturnPositionEscapeUnreachable.lean`).
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` rather than
//! `size_t`/`unsigned long`, no plain `long` at contract positions, no
//! `typedef enum`, no `#include`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, LegacyDiagnosticKind,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::ResourceContracts;

const ALLOC_CONTRACTS_QV: &str = "\
module contract;

extern fn q_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

// LLP64-safe prelude: `__SIZE_TYPE__` for `size_t`, no `#include`, no plain
// `long`/`unsigned long` at contract positions, no `typedef enum`.
const HEADERS: &str = r#"
struct link_node {
    struct link_node *next;
    int tag;
};
struct chain_view {
    struct link_node *head;
};
extern void *q_alloc(__SIZE_TYPE__ n);
extern void q_free(void *p);
extern void *uncontracted_get(void);
"#;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent RETURN-POSITION-ESCAPE-UNREACHABLE test: {reason}");
            false
        }
    }
}

fn load_contracts() -> ResourceContracts {
    let sources: BTreeMap<String, String> = [(
        "test/return_position_escape_unreachable.qv".to_owned(),
        ALLOC_CONTRACTS_QV.to_owned(),
    )]
    .into_iter()
    .collect();
    load_resource_contract_sources(&sources).expect("test .qv contract module loads")
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
    }

    fn has_custody_conflict(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::CustodyConflict { .. }))
    }
}

fn run_subject(source: &str, contracts: &ResourceContracts) -> Run {
    let text = format!("{HEADERS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            dialect: CCompilerDialect::Gnu17,
            ..Default::default()
        },
        "subject",
        contracts,
        "contracts: the case's own set",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe certificate must recheck");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let result = summary
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

/// Negative fail-closed control 1: returning a released pointer diagnoses
/// `CustodyConflict` and stays non-`Safe`.
#[test]
fn returning_released_pointer_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
void *subject(void) {
    void *p = q_alloc(16);
    if (!p) {
        return 0;
    }
    q_free(p);
    return p;
}
"#,
        &contracts,
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "returning a released pointer must never certify Safe: {run:?}"
    );
    assert!(
        run.has_custody_conflict(),
        "returning a released pointer must diagnose CustodyConflict: {run:?}"
    );
}

/// Negative fail-closed control 2: returning a second live allocation while
/// leaking the first diagnoses `Leak` and stays non-`Safe`.
#[test]
fn returning_second_live_while_leaking_first_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
void *subject(void) {
    void *a = q_alloc(16);
    if (!a) {
        return 0;
    }
    void *b = q_alloc(16);
    if (!b) {
        q_free(a);
        return 0;
    }
    return b;
}
"#,
        &contracts,
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "returning a second live allocation while leaking the first must never certify Safe: {run:?}"
    );
    assert!(
        run.has_leak(),
        "leaking the first allocation while returning the second must diagnose Leak: {run:?}"
    );
}

/// Negative fail-closed control 3: returning an uncontracted call result while
/// holding a live allocation stays non-`Safe`.
#[test]
fn returning_uncontracted_call_while_holding_live_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
void *subject(void) {
    void *a = q_alloc(16);
    if (!a) {
        return 0;
    }
    return uncontracted_get();
}
"#,
        &contracts,
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "returning an uncontracted call result while holding a live allocation must never certify Safe: {run:?}"
    );
}

/// Negative fail-closed control 4: returning a pointer-arithmetic offset over a
/// live allocation refuses via `OffsetReturn` and stays non-`Safe`.
#[test]
fn returning_offset_pointer_over_live_alloc_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
char *subject(void) {
    char *p = (char *)q_alloc(16);
    if (!p) {
        return 0;
    }
    return p + 1;
}
"#,
        &contracts,
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "returning a pointer-arithmetic offset over a live allocation must never certify Safe: {run:?}"
    );
}

/// Negative fail-closed control 5: returning an interior field address
/// (`&node->next`) over a live allocation refuses and stays non-`Safe`.
#[test]
fn returning_interior_field_address_over_live_alloc_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
struct link_node **subject(void) {
    struct link_node *node = (struct link_node *)q_alloc(sizeof(struct link_node));
    if (!node) {
        return 0;
    }
    return &node->next;
}
"#,
        &contracts,
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "returning an interior field address over a live allocation must never certify Safe: {run:?}"
    );
}

/// Negative fail-closed control 6: returning an untracked F4 pointer chain
/// (`view->head->next`, hitting the `RETURN-POSITION-ESCAPE-UNREACHABLE`
/// backstop) while holding a live local allocation leaks that allocation and
/// stays non-`Safe`.
#[test]
fn returning_untracked_chain_while_holding_live_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
struct link_node *subject(struct chain_view *view) {
    void *a = q_alloc(16);
    if (!a) {
        return 0;
    }
    return view->head->next;
}
"#,
        &contracts,
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "returning an untracked F4 pointer chain while holding a live allocation must never certify Safe: {run:?}"
    );
    assert!(
        run.has_leak(),
        "returning an untracked F4 pointer chain must not discharge a live local allocation: {run:?}"
    );
}

/// Positive control 1: returning a live owned allocation directly escapes
/// cleanly and certifies `AnalysisStatus::Safe`.
#[test]
fn direct_live_owned_return_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
void *subject(void) {
    void *p = q_alloc(16);
    if (!p) {
        return 0;
    }
    return p;
}
"#,
        &contracts,
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "returning a live owned allocation directly must certify Safe: {run:?}"
    );
}

/// Positive control 2: releasing a first allocation and returning a second live
/// allocation certifies `AnalysisStatus::Safe`.
#[test]
fn release_first_and_return_second_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
void *subject(void) {
    void *a = q_alloc(16);
    if (!a) {
        return 0;
    }
    void *b = q_alloc(16);
    if (!b) {
        q_free(a);
        return 0;
    }
    q_free(a);
    return b;
}
"#,
        &contracts,
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "releasing the first allocation and returning the second must certify Safe: {run:?}"
    );
}

/// Positive control 3: returning an untracked F4 pointer chain with no live
/// local obligations certifies `AnalysisStatus::Safe`.
#[test]
fn untracked_chain_return_with_no_live_alloc_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts();
    let run = run_subject(
        r#"
struct link_node *subject(struct chain_view *view) {
    return view->head->next;
}
"#,
        &contracts,
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "returning an untracked F4 pointer chain with no live obligations must certify Safe: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/return_position_escape_unreachable.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_position_escape_unreachable",
        "subject",
        "return_position_escape_unreachable",
        &verdict_lock::canonical_contracts_sha256(&[(
            "test/return_position_escape_unreachable.qv",
            ALLOC_CONTRACTS_QV,
        )]),
        &[
            (
                "returning_released_pointer_stays_non_safe",
                returning_released_pointer_stays_non_safe as fn(),
            ),
            (
                "returning_second_live_while_leaking_first_stays_non_safe",
                returning_second_live_while_leaking_first_stays_non_safe as fn(),
            ),
            (
                "returning_uncontracted_call_while_holding_live_stays_non_safe",
                returning_uncontracted_call_while_holding_live_stays_non_safe as fn(),
            ),
            (
                "returning_offset_pointer_over_live_alloc_stays_non_safe",
                returning_offset_pointer_over_live_alloc_stays_non_safe as fn(),
            ),
            (
                "returning_interior_field_address_over_live_alloc_stays_non_safe",
                returning_interior_field_address_over_live_alloc_stays_non_safe as fn(),
            ),
            (
                "returning_untracked_chain_while_holding_live_stays_non_safe",
                returning_untracked_chain_while_holding_live_stays_non_safe as fn(),
            ),
            (
                "direct_live_owned_return_certifies_safe",
                direct_live_owned_return_certifies_safe as fn(),
            ),
            (
                "release_first_and_return_second_certifies_safe",
                release_first_and_return_second_certifies_safe as fn(),
            ),
            (
                "untracked_chain_return_with_no_live_alloc_certifies_safe",
                untracked_chain_return_with_no_live_alloc_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_position_escape_unreachable.verdicts.lock"
    ));
}
