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

//! Card CG23-DISPOSITION-TEST-POSITIONS (gateway rule 11r): a return-code
//! disposition is instantiated only by a whole `if` condition — either
//! directly testing the call (`if (f(&p) == 0)`) or testing the variable
//! assigned by the immediately preceding statement (`rc = f(&p); if (rc == 0)`).
//! Loops (`while`/`for`/`do`), connectives (`&&`/`||`/`?:`), `switch`,
//! intervening statements between assignment and `if`, and untested calls
//! refuse fail-closed (non-`Safe`, never promoted to `Safe`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long`, no
//! `typedef enum`, one `subject` function per `source` string). Contracts are
//! synthetic trusted test assumptions; a `Safe` here is `Safe` over them and
//! promotes nothing.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;

extern fn f(out: ptr<mut, ptr<mut, u8>>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_on_return(eq, 0, resource_out(out, nonnull));
    ensures normal resource_on_return(ne, 0, resource_borrowed(out));
    ensures normal resource_return_none();
};

extern fn x_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

// `__SIZE_TYPE__` keeps `size_t` target-exact across LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
int f(void **out);
void x_free(void *p);
";

const UNTESTED: &str = "relational-untested";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "disposition_test_positions.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the CG23-DISPOSITION-TEST-POSITIONS fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CG23-DISPOSITION-TEST-POSITIONS test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Outcome {
    status: AnalysisStatus,
    unsupported: Vec<String>,
}

impl Outcome {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
    fn refused_with(&self, key: &str) -> bool {
        self.unsupported.iter().any(|d| d.contains(key))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn run(source: &str) -> Outcome {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = summary_of(&outcome)
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("no row for `subject`: {outcome:?}"));
    Outcome {
        status: result.status,
        unsupported: result
            .diagnostics
            .iter()
            .filter_map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                _ => None,
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: non-admitted test positions
// ---------------------------------------------------------------------------

#[test]
fn loop_conditions_refuse_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *p; while (f(&p) == 0) { x_free(p); } }",
        "void subject(void) { void *p; for (; f(&p) == 0; ) { x_free(p); } }",
        "void subject(void) { void *p; do { } while (f(&p) == 0); }",
    ] {
        let outcome = run(source);
        assert!(
            !outcome.safe(),
            "loop condition must never certify Safe: {source}\n{outcome:?}"
        );
    }
}

#[test]
fn compound_connectives_refuse_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int flag) { void *p; if (flag && f(&p) == 0) { x_free(p); } }",
        "void subject(int flag) { void *p; if (flag || f(&p) == 0) { x_free(p); } }",
        "void subject(int flag) { void *p; if (flag ? (f(&p) == 0) : 0) { x_free(p); } }",
    ] {
        let outcome = run(source);
        assert!(
            !outcome.safe(),
            "compound connective must never certify Safe: {source}\n{outcome:?}"
        );
    }
}

#[test]
fn switch_selector_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let source = "void subject(void) { void *p; switch (f(&p)) { case 0: x_free(p); break; default: break; } }";
    let outcome = run(source);
    assert!(
        !outcome.safe(),
        "switch selector must never certify Safe: {source}\n{outcome:?}"
    );
}

#[test]
fn intervening_statement_between_assign_and_if_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let source = "void subject(void) { void *p; int rc; int x = 0; rc = f(&p); x = 1; if (rc == 0) { x_free(p); } (void)x; }";
    let outcome = run(source);
    assert!(
        !outcome.safe(),
        "intervening statement must never certify Safe: {source}\n{outcome:?}"
    );
    assert!(
        outcome.refused_with(UNTESTED),
        "intervening statement must refuse as {UNTESTED}: {source}\n{outcome:?}"
    );
}

#[test]
fn untested_call_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let source = "void subject(void) { void *p; f(&p); }";
    let outcome = run(source);
    assert!(
        !outcome.safe(),
        "untested call must never certify Safe: {source}\n{outcome:?}"
    );
    assert!(
        outcome.refused_with(UNTESTED),
        "untested call must refuse as {UNTESTED}: {source}\n{outcome:?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls: whole `if` condition and immediate-assign-then-`if`
// ---------------------------------------------------------------------------

#[test]
fn whole_if_call_certifies_safe_with_rechecked_certificate() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    let source = "void subject(void) { void *p; if (f(&p) == 0) { x_free(p); } }";
    let outcome = run(source);
    assert!(
        outcome.safe(),
        "direct whole `if` call must certify Safe with rechecked certificate: {source}\n{outcome:?}"
    );
}

#[test]
fn immediate_assign_then_if_certifies_safe_with_rechecked_certificate() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    let source = "void subject(void) { void *p; int rc; rc = f(&p); if (rc == 0) { x_free(p); } }";
    let outcome = run(source);
    assert!(
        outcome.safe(),
        "immediate assign followed by `if` must certify Safe with rechecked certificate: {source}\n{outcome:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/disposition_test_positions.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "disposition_test_positions",
        "subject",
        "disposition_test_positions",
        &verdict_lock::canonical_contracts_sha256(&[(
            "disposition_test_positions.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "loop_conditions_refuse_fail_closed",
                loop_conditions_refuse_fail_closed as fn(),
            ),
            (
                "compound_connectives_refuse_fail_closed",
                compound_connectives_refuse_fail_closed as fn(),
            ),
            (
                "switch_selector_refuses_fail_closed",
                switch_selector_refuses_fail_closed as fn(),
            ),
            (
                "intervening_statement_between_assign_and_if_refuses_fail_closed",
                intervening_statement_between_assign_and_if_refuses_fail_closed as fn(),
            ),
            (
                "untested_call_refuses_fail_closed",
                untested_call_refuses_fail_closed as fn(),
            ),
            (
                "whole_if_call_certifies_safe_with_rechecked_certificate",
                whole_if_call_certifies_safe_with_rechecked_certificate as fn(),
            ),
            (
                "immediate_assign_then_if_certifies_safe_with_rechecked_certificate",
                immediate_assign_then_if_certifies_safe_with_rechecked_certificate as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/disposition_test_positions.verdicts.lock"
    ));
}
