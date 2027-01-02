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

//! Card `RETURN-POSITION-SUBSHAPE-B`: conformance boundary for
//! `return CALL(args);` with a non-neutral contract or summary.
//!
//! - Negative fail-closed controls:
//!   1. `return uncontracted_fn(p);` stays `Unknown` (non-`Safe`).
//!   2. Returning a custody-bearing `Owned` pointer in a scalar function
//!      (`return q_alloc() != 0;`, `return (__SIZE_TYPE__)q_alloc();`) stays
//!      `Unknown` (non-`Safe`).
//!   3. `return r_release_code(s->p);` (custody-taking place actual) stays
//!      `Unknown` (non-`Safe`).
//!   4. `void *p = q_alloc(); q_free(p); return r_release_code(p);` reports
//!      `Unsafe` (double release, non-`Safe`).
//!   5. `void *p = q_alloc(); return r_borrow_code(p);` reports `Unsafe`
//!      (leak of `p`, non-`Safe`).
//!   6. `void *p = q_alloc(); return q_realloc(p, 16);` stays `Unknown`
//!      (reallocated result refused, non-`Safe`).
//! - Positive controls:
//!   7. `return r_borrow_code(p);` on a formal `void *p` certifies `Safe`
//!   (with certificate recheck).
//!   8. `return q_alloc();` returning fresh owned custody certifies `Safe`
//!   (with certificate recheck).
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
struct Holder {
    void *p;
};
void *q_alloc(void);
void q_free(void *p);
void *q_realloc(void *p, size_t size);
int r_borrow_code(void *p);
int r_release_code(void *p);
int uncontracted_fn(void *p);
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

extern fn q_realloc(p: ptr<mut, u8>, size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_owned(p, nonnull);
    ensures normal resource_borrowed(size);
    ensures normal resource_return_reallocated(p, nullable);
};

extern fn r_borrow_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn r_release_code(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "return_position_subshape_b.qcore".to_owned(),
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
// 1. Negative control: uncontracted call in return position stays Unknown
// ---------------------------------------------------------------------------

#[test]
fn uncontracted_return_call_stays_unknown() {
    if !clang_available() {
        return;
    }
    let source = "int subject(void *p) { return uncontracted_fn(p); }";
    let res = run(source);
    assert!(
        res.unknown() && !res.safe(),
        "uncontracted return call must stay Unknown: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 2. Negative control: custody-bearing pointer call in scalar return stays
//    non-Safe
// ---------------------------------------------------------------------------

#[test]
fn custody_bearing_return_call_in_scalar_function_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(void) { return q_alloc() != 0; }",
        "size_t subject(void) { return (size_t)q_alloc(); }",
    ] {
        let res = run(source);
        assert!(
            !res.safe(),
            "custody-bearing call in scalar return must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative control: custody-taking place actual in return position stays
//    non-Safe
// ---------------------------------------------------------------------------

#[test]
fn release_place_actual_in_return_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(struct Holder *s) { return r_release_code(s->p); }";
    let res = run(source);
    assert!(
        !res.safe(),
        "custody-taking place actual in return call must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 4. Negative control: releasing an already-freed pointer in return position
//    reports Unsafe (double release)
// ---------------------------------------------------------------------------

#[test]
fn release_already_freed_in_return_reports_unsafe() {
    if !clang_available() {
        return;
    }
    let source = "\
int subject(void) {
    void *p = q_alloc();
    q_free(p);
    return r_release_code(p);
}";
    let res = run(source);
    assert!(
        res.unsafe_verdict() && !res.safe(),
        "releasing already-freed pointer in return call must report Unsafe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 5. Negative control: borrowing a live owned local in return position
//    reports Unsafe (leak)
// ---------------------------------------------------------------------------

#[test]
fn borrow_live_local_in_return_reports_unsafe() {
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
        "borrowing live local in return call without releasing must report Unsafe (leak): {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 6. Negative control: reallocated result in return position stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn reallocated_return_call_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let source = "\
void *subject(void) {
    void *p = q_alloc();
    return q_realloc(p, 16);
}";
    let res = run(source);
    assert!(
        !res.safe(),
        "reallocated return call must stay non-Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 7. Positive control: contracted borrow on formal void *p certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn borrow_formal_in_return_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(void *p) { return r_borrow_code(p); }";
    let res = run(source);
    assert!(
        res.safe(),
        "contracted borrow return call on formal void *p must certify Safe: {source}\n{res:?}"
    );
}

// ---------------------------------------------------------------------------
// 8. Positive control: returning fresh owned q_alloc() certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn owned_alloc_in_return_certifies_safe() {
    if !clang_available() {
        return;
    }
    let source = "void *subject(void) { return q_alloc(); }";
    let res = run(source);
    assert!(
        res.safe(),
        "returning fresh owned q_alloc() must certify Safe: {source}\n{res:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/return_position_subshape_b.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "return_position_subshape_b",
        "subject",
        "return_position_subshape_b",
        &verdict_lock::canonical_contracts_sha256(&[(
            "return_position_subshape_b.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_return_call_stays_unknown",
                uncontracted_return_call_stays_unknown as fn(),
            ),
            (
                "custody_bearing_return_call_in_scalar_function_stays_non_safe",
                custody_bearing_return_call_in_scalar_function_stays_non_safe as fn(),
            ),
            (
                "release_place_actual_in_return_stays_non_safe",
                release_place_actual_in_return_stays_non_safe as fn(),
            ),
            (
                "release_already_freed_in_return_reports_unsafe",
                release_already_freed_in_return_reports_unsafe as fn(),
            ),
            (
                "borrow_live_local_in_return_reports_unsafe",
                borrow_live_local_in_return_reports_unsafe as fn(),
            ),
            (
                "reallocated_return_call_stays_non_safe",
                reallocated_return_call_stays_non_safe as fn(),
            ),
            (
                "borrow_formal_in_return_certifies_safe",
                borrow_formal_in_return_certifies_safe as fn(),
            ),
            (
                "owned_alloc_in_return_certifies_safe",
                owned_alloc_in_return_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/return_position_subshape_b.verdicts.lock"
    ));
}
