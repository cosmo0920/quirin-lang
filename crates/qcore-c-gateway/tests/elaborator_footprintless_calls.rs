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

//! Card **CG05-ELABORATOR-FOOTPRINTLESS-CALLS**:
//! conformance suite for the fail-closed boundary on elaborated statements,
//! conditions, and returns whose inner or top-level call has no contract
//! footprint in force (comma statements, compound assignments, cast/operator
//! sequences, elaborated conditions, and elaborated returns), paired with
//! positive controls whose every call carries a contract footprint.
//!
//! Every fixture uses only LLP64-safe types (`__SIZE_TYPE__`, no plain `long`
//! at contract positions, no `typedef enum`) and one isolated translation unit
//! per test case.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;

extern fn q_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nonnull);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn r_borrow_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
int opaque_step(void *p);
int opaque_i(void);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "elaborator_footprintless_calls.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("CG05 elaborator-footprintless-calls contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!(
                "skipping Clang-dependent CG05-ELABORATOR-FOOTPRINTLESS-CALLS test: {reason}"
            );
            false
        }
    }
}

#[allow(dead_code)]
#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }
}

fn run_subject(body: &str) -> Run {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    };
    let Some(result) = summary.and_then(|s| s.functions.get("subject")) else {
        let reason = match &outcome {
            UnrestrictedLegacyResult::Unknown { reason, .. } => reason.clone(),
            other => panic!("unexpected outcome without `subject`: {other:?}"),
        };
        return Run {
            status: AnalysisStatus::Unknown,
            diagnostics: vec![reason],
        };
    };
    Run {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => description.clone(),
                other => format!("{other:?}"),
            })
            .collect(),
    }
}

/// Negative fail-closed: uncontracted call inside a comma statement
/// (`(void)opaque_step(p), q_free(p);`) must stay refused (`!safe()`).
#[test]
fn uncontracted_call_in_comma_statement_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
void subject(void) {
    void *p = q_alloc();
    (void)opaque_step(p), q_free(p);
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "(void)opaque_step(p), q_free(p) must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Negative fail-closed: uncontracted call inside a compound assignment
/// (`x += opaque_i();`) must stay refused (`!safe()`).
#[test]
fn uncontracted_call_in_compound_assignment_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int subject(void) {
    int x = 0;
    x += opaque_i();
    return x;
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "x += opaque_i() must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Negative fail-closed: uncontracted call inside a cast/operator sequence
/// (`x = (int)opaque_i();`) must stay refused (`!safe()`).
#[test]
fn uncontracted_call_in_cast_sequence_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int subject(void) {
    int x = 0;
    x = (int)opaque_i();
    return x;
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "x = (int)opaque_i() must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Negative fail-closed: uncontracted call inside an elaborated condition
/// (`if ((x = opaque_i()) > 0)`) must stay refused (`!safe()`).
#[test]
fn uncontracted_call_in_elaborated_condition_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int subject(void) {
    int x = 0;
    if ((x = opaque_i()) > 0) {
        return x;
    }
    return 0;
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "if ((x = opaque_i()) > 0) must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Negative fail-closed: uncontracted call inside an elaborated return
/// (`return (x = opaque_i()), 0;`) must stay refused (`!safe()`).
#[test]
fn uncontracted_call_in_elaborated_return_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int subject(void) {
    int x = 0;
    return (x = opaque_i()), 0;
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "return (x = opaque_i()), 0 must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Positive control: elaborated comma/assignment sequence using only
/// contracted calls (`int x = 0; (void)r_borrow_code(p), x = r_borrow_code(p);`)
/// certifies `Safe`.
#[test]
fn contracted_calls_in_elaborated_comma_sequence_certify_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int subject(void *p) {
    int x = 0;
    (void)r_borrow_code(p), x = r_borrow_code(p);
    return x;
}
",
    );
    assert!(
        run.safe(),
        "int x = 0; (void)r_borrow_code(p), x = r_borrow_code(p); should certify Safe: {run:?}"
    );
}

/// Positive control: elaborated compound assignment using a contracted call
/// (`x += r_borrow_code(p);`) certifies `Safe`.
#[test]
fn contracted_call_in_elaborated_compound_assignment_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int subject(void *p) {
    int x = 0;
    x += r_borrow_code(p);
    return x;
}
",
    );
    assert!(
        run.safe(),
        "x += r_borrow_code(p) should certify Safe: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/elaborator_footprintless_calls.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "elaborator_footprintless_calls",
        "subject",
        "elaborator_footprintless_calls",
        &verdict_lock::canonical_contracts_sha256(&[(
            "elaborator_footprintless_calls.qv",
            CONTRACTS,
        )]),
        &[
            (
                "uncontracted_call_in_comma_statement_is_refused",
                uncontracted_call_in_comma_statement_is_refused as fn(),
            ),
            (
                "uncontracted_call_in_compound_assignment_is_refused",
                uncontracted_call_in_compound_assignment_is_refused as fn(),
            ),
            (
                "uncontracted_call_in_cast_sequence_is_refused",
                uncontracted_call_in_cast_sequence_is_refused as fn(),
            ),
            (
                "uncontracted_call_in_elaborated_condition_is_refused",
                uncontracted_call_in_elaborated_condition_is_refused as fn(),
            ),
            (
                "uncontracted_call_in_elaborated_return_is_refused",
                uncontracted_call_in_elaborated_return_is_refused as fn(),
            ),
            (
                "contracted_calls_in_elaborated_comma_sequence_certify_safe",
                contracted_calls_in_elaborated_comma_sequence_certify_safe as fn(),
            ),
            (
                "contracted_call_in_elaborated_compound_assignment_certifies_safe",
                contracted_call_in_elaborated_compound_assignment_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/elaborator_footprintless_calls.verdicts.lock"
    ));
}
