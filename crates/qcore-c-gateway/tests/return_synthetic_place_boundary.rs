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

//! Card `RETURN-CALL-SYNTHETIC-PLACE-PRESENTED`: conformance boundary for the
//! reserved synthetic return-call place (`RETURN_RESULT_PLACE` =
//! `__qcore_returned_value`).
//!
//! - Negative fail-closed controls:
//!   1. Source declaring a local variable named `__qcore_returned_value` and
//!      returning a contracted call (`return r_borrow_code(p);` or
//!      `return q_alloc();`) stays non-`Safe` (`Unknown`).
//!   2. Source declaring a formal parameter named `__qcore_returned_value` and
//!      returning `r_borrow_code(__qcore_returned_value)` stays non-`Safe`
//!      (`Unknown`).
//!   3. Returning an uncontracted call `return opaque_fn(p);` stays `Unknown`
//!      (non-`Safe`).
//!   4. Returning a leaking call `void *p = q_alloc(); return r_borrow_code(p);`
//!      reports `Unsafe` (non-`Safe`), both without and with a local
//!      `__qcore_returned_value` declaration.
//! - Positive controls:
//!   5. Clean `return r_borrow_code(p);` without synthetic-name collision
//!   certifies `Safe` (with certificate recheck).
//!   6. Clean `return q_alloc();` without synthetic-name collision certifies
//!   `Safe` (with certificate recheck).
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
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(void);
void q_free(void *p);
int r_borrow_code(void *p);
int opaque_fn(void *p);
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

extern fn r_borrow_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "return_synthetic_place_boundary.qcore".to_owned(),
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

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn unsafe_verdict(&self) -> bool {
        self.status == AnalysisStatus::Unsafe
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
// 1. Negative controls: local or parameter declaring the reserved synthetic
//    place (`__qcore_returned_value`) refuses return-call desugaring
// ---------------------------------------------------------------------------

#[test]
fn local_with_reserved_synthetic_name_and_borrow_return_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *p) {
    int __qcore_returned_value = 0;
    return r_borrow_code(p);
}";
    let res = run(source);
    assert!(
        res.unknown() && !res.safe(),
        "local declaring reserved synthetic place must refuse fail-closed: {source}\n{res:?}"
    );
}

#[test]
fn local_with_reserved_synthetic_name_and_owned_return_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void *subject(void) {
    int __qcore_returned_value = 0;
    return q_alloc();
}";
    let res = run(source);
    assert!(
        res.unknown() && !res.safe(),
        "local declaring reserved synthetic place with owned return must stay non-Safe: {source}\n{res:?}"
    );
}

#[test]
fn formal_with_reserved_synthetic_name_and_borrow_return_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void *__qcore_returned_value) {
    return r_borrow_code(__qcore_returned_value);
}";
    let res = run(source);
    assert!(
        res.unknown() && !res.safe(),
        "formal declaring reserved synthetic place must refuse fail-closed: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative control: uncontracted return call stays Unknown
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_return_call_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "int subject(void *p) { return opaque_fn(p); }";
    let res = run(source);
    assert!(
        res.unknown() && !res.safe(),
        "uncontracted return call must stay Unknown: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 3. Negative controls: leaking return call is Unsafe (with or without
//    reserved synthetic-place collision)
// ---------------------------------------------------------------------------

#[test]
fn leaking_return_call_is_unsafe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void) {
    void *p = q_alloc();
    return r_borrow_code(p);
}";
    let res = run(source);
    assert!(
        res.unsafe_verdict() && !res.safe(),
        "leaking return call must report Unsafe: {source}\n{res:?}"
    );
}

#[test]
fn leaking_return_call_with_reserved_synthetic_name_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void) {
    int __qcore_returned_value = 0;
    void *p = q_alloc();
    return r_borrow_code(p);
}";
    let res = run(source);
    assert!(
        !res.safe(),
        "leaking return call with reserved synthetic name must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Positive controls: clean return calls without synthetic-name collision
//    certify Safe
// ---------------------------------------------------------------------------

#[test]
fn clean_borrow_return_call_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(void *p) { return r_borrow_code(p); }";
    let res = run(source);
    assert!(
        res.safe(),
        "clean return r_borrow_code(p) without synthetic-name collision must certify Safe: {source}\n{res:?}"
    );
}

#[test]
fn clean_owned_return_call_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "void *subject(void) { return q_alloc(); }";
    let res = run(source);
    assert!(
        res.safe(),
        "clean return q_alloc() without synthetic-name collision must certify Safe: {source}\n{res:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/return_synthetic_place_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_synthetic_place_boundary",
        "subject",
        "return_synthetic_place_boundary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "return_synthetic_place_boundary.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "local_with_reserved_synthetic_name_and_borrow_return_stays_non_safe",
                local_with_reserved_synthetic_name_and_borrow_return_stays_non_safe as fn(),
            ),
            (
                "local_with_reserved_synthetic_name_and_owned_return_stays_non_safe",
                local_with_reserved_synthetic_name_and_owned_return_stays_non_safe as fn(),
            ),
            (
                "formal_with_reserved_synthetic_name_and_borrow_return_stays_non_safe",
                formal_with_reserved_synthetic_name_and_borrow_return_stays_non_safe as fn(),
            ),
            (
                "uncontracted_return_call_stays_unknown",
                uncontracted_return_call_stays_unknown as fn(),
            ),
            (
                "leaking_return_call_is_unsafe",
                leaking_return_call_is_unsafe as fn(),
            ),
            (
                "leaking_return_call_with_reserved_synthetic_name_stays_non_safe",
                leaking_return_call_with_reserved_synthetic_name_stays_non_safe as fn(),
            ),
            (
                "clean_borrow_return_call_certifies_safe",
                clean_borrow_return_call_certifies_safe as fn(),
            ),
            (
                "clean_owned_return_call_certifies_safe",
                clean_owned_return_call_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_synthetic_place_boundary.verdicts.lock"
    ));
}
