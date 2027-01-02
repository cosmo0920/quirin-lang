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

//! Card CG11-UNREAD-POINTER-PLACES (gateway rule 10v / 10t):
//! pointer-typed store destinations that CG10's place grammar does not read
//! as admitted record-member destinations stay refused fail-closed (`!safe()`):
//!
//! (a) out-parameter dereference without contract (`*pp = 0;`, `(*pp) = 0;`,
//!     `*pp = q_alloc();` on `void **pp`);
//! (b) pointer-array element write through a formal (`arr[i] = 0;` on
//!     `void **arr`);
//! (c) double-dereference pointer store (`**ppp = 0;` on `void ***ppp`);
//! (d) pointer-arithmetic destination (`*(pp + 1) = 0;` on `void **pp`).
//!
//! Positive controls confirm that CG10-admitted single-hop formal struct
//! pointer stores (`s->p = 0;`) on an untracked formal `struct S *s` certify
//! `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
// Bit-field `bf` forces pointer stores through rule 10v rather than W45's lexical reader.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
struct I { void *p; int x; };
struct S { int a; unsigned bf : 3; void *p; struct I in; void *slots[4]; };
void *q_alloc(void);
void q_free(void *p);
";

const CONTRACTS_TEXT: &str = "\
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
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "unread_pointer_places.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    #[allow(dead_code)]
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
}

fn run(source: &str) -> Run {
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

// ---------------------------------------------------------------------------
// (a) Out-parameter dereference without contract (fail-closed: never Safe)
// ---------------------------------------------------------------------------

#[test]
fn out_parameter_dereference_without_contract_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void **pp) { *pp = 0; }",
        "void subject(void **pp) { (*pp) = 0; }",
        "void subject(void **pp, void *p) { *pp = p; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "out-parameter dereference without contract must stay refused: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (b) Pointer-array element write through a formal (fail-closed: never Safe)
// ---------------------------------------------------------------------------

#[test]
fn formal_pointer_array_element_write_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void **arr, int i) { arr[i] = 0; }",
        "void subject(void **arr) { arr[0] = (void *) 0; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "pointer-array element write through formal must stay refused: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (c) Double-dereference pointer store (fail-closed: never Safe)
// ---------------------------------------------------------------------------

#[test]
fn double_dereference_pointer_store_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void ***ppp) { **ppp = 0; }",
        "void subject(void ***ppp) { **ppp = (void *) 0; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "double-dereference pointer store must stay refused: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// (d) Pointer-arithmetic destination (fail-closed: never Safe)
// ---------------------------------------------------------------------------

#[test]
fn pointer_arithmetic_destination_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void **pp) { *(pp + 1) = 0; }",
        "void subject(void **pp, int i) { *(pp + i) = 0; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "pointer-arithmetic destination must stay refused: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive control: single-hop formal struct pointer store certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn single_hop_formal_struct_pointer_store_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(struct S *s) { s->p = 0; }",
        "void subject(struct S *s) { s->p = (void *) 0; }",
        "void subject(struct S *s) { s->in.p = 0; }",
        "void subject(struct S *s, int i) { s->slots[i] = 0; }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "CG10-admitted formal struct pointer store must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/unread_pointer_places.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "unread_pointer_places",
        "subject",
        "unread_pointer_places",
        &verdict_lock::canonical_contracts_sha256(&[(
            "unread_pointer_places.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "out_parameter_dereference_without_contract_stays_refused",
                out_parameter_dereference_without_contract_stays_refused as fn(),
            ),
            (
                "formal_pointer_array_element_write_stays_refused",
                formal_pointer_array_element_write_stays_refused as fn(),
            ),
            (
                "double_dereference_pointer_store_stays_refused",
                double_dereference_pointer_store_stays_refused as fn(),
            ),
            (
                "pointer_arithmetic_destination_stays_refused",
                pointer_arithmetic_destination_stays_refused as fn(),
            ),
            (
                "single_hop_formal_struct_pointer_store_certifies_safe",
                single_hop_formal_struct_pointer_store_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/unread_pointer_places.verdicts.lock"));
}
