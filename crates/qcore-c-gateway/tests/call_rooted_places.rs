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

//! Card **CG05-CALL-ROOTED-PLACES**:
//! conformance suite for the fail-closed boundary on places whose address or
//! base holds a function call (`get_rec(r)->a = 1;`, `int x = get_rec(r)->a;`,
//! `*get_errno() = 0;`, `a[get_idx()] = 1;`).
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

extern fn get_rec(r: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(r);
    ensures normal resource_return_none();
};

extern fn get_errno() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn get_idx() -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};
";

const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct S { int a; };
struct S *get_rec(void *r);
int *get_errno(void);
int get_idx(void);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "call_rooted_places.qv".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("CG05 call-rooted-places contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CG05-CALL-ROOTED-PLACES test: {reason}");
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

/// Negative fail-closed: member write through a contracted call result
/// (`get_rec(r)->a = 1;`) must stay refused (`!safe()`).
#[test]
fn member_write_through_call_result_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
void subject(void *r) {
    get_rec(r)->a = 1;
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "get_rec(r)->a = 1 must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Negative fail-closed: member read through a contracted call result
/// (`int x = get_rec(r)->a;`) must stay refused (`!safe()`).
#[test]
fn member_read_through_call_result_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int subject(void *r) {
    int x = get_rec(r)->a;
    return x;
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "int x = get_rec(r)->a must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Negative fail-closed: dereference write through an uncontracted call result
/// (`*opaque_errno() = 0;`) must stay refused (`!safe()`).
#[test]
fn dereference_write_through_call_result_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int *opaque_errno(void);
void subject(void) {
    *opaque_errno() = 0;
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "*opaque_errno() = 0 must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Negative fail-closed: array subscript write with an uncontracted call index
/// (`a[opaque_idx()] = 1;`) must stay refused (`!safe()`).
#[test]
fn array_subscript_write_with_call_index_is_refused() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
int opaque_idx(void);
void subject(int *a) {
    a[opaque_idx()] = 1;
}
",
    );
    assert!(
        !run.safe() && run.unknown(),
        "a[opaque_idx()] = 1 must refuse fail-closed as Unknown: {run:?}"
    );
}

/// Positive control: storing the contracted borrowed call result into a local
/// variable first (`struct S *s = get_rec(r); s->a = 1;`) separates the call
/// from the member access and certifies `Safe`.
#[test]
fn local_binding_of_call_result_then_member_write_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = run_subject(
        "\
void subject(void *r) {
    struct S *s = get_rec(r);
    s->a = 1;
}
",
    );
    assert!(
        run.safe(),
        "struct S *s = get_rec(r); s->a = 1 should certify Safe: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/call_rooted_places.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "call_rooted_places",
        "subject",
        "call_rooted_places",
        &verdict_lock::canonical_contracts_sha256(&[("call_rooted_places.qv", CONTRACTS)]),
        &[
            (
                "member_write_through_call_result_is_refused",
                member_write_through_call_result_is_refused as fn(),
            ),
            (
                "member_read_through_call_result_is_refused",
                member_read_through_call_result_is_refused as fn(),
            ),
            (
                "dereference_write_through_call_result_is_refused",
                dereference_write_through_call_result_is_refused as fn(),
            ),
            (
                "array_subscript_write_with_call_index_is_refused",
                array_subscript_write_with_call_index_is_refused as fn(),
            ),
            (
                "local_binding_of_call_result_then_member_write_certifies_safe",
                local_binding_of_call_result_then_member_write_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/call_rooted_places.verdicts.lock"));
}
