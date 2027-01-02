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

//! Card `CALLBACK-STORED-IN-FRAME-MAP` (gateway rules 11p, 13y):
//! A callback stored into a frame-local struct or array map initializer and
//! invoked through that map (`map.cb(p)` or `map[i].cb(p)`) has no closed
//! registry contract covering it and must stay fail-closed
//! (`AnalysisStatus::Unknown`, never `Safe`).
//!
//! - Negative fail-closed controls (without and with tracked allocations):
//!   1. Mutable frame-local struct map initializer (`struct cb_map map = { q_observe };`
//!      and designated `{ .cb = q_observe }`), invoked via `map.cb(p)`, stays
//!      `AnalysisStatus::Unknown`.
//!   2. Mutable frame-local array-of-struct map initializer
//!      (`struct cb_map maps[2] = { { q_observe }, { q_observe } };`), invoked
//!      via `maps[i].cb(p)` and `maps[0].cb(p)`, stays `AnalysisStatus::Unknown`.
//!   3. Frame-local struct and array map initializers storing a callback formal
//!      (`struct cb_map map = { cb };`, `const struct cb_map map = { cb };`,
//!      `const struct cb_map maps[2] = { { cb }, { q_observe } };`), invoked
//!      through the map, stay `AnalysisStatus::Unknown`.
//!   4. Rule 13y body-validation withdrawal: a wrapper declared with
//!      `resource_callback_invoked(cb, p)` whose defining body stores `cb` into
//!      a frame-local map initializer (`struct cb_map map = { cb }; map.cb(p);`
//!      or `const struct cb_map map = { cb }; map.cb(p);`) is withdrawn in its
//!      defining unit (`callback-withdrawn`), so callers stay
//!      `AnalysisStatus::Unknown`.
//! - Positive controls (without and with tracked allocations):
//!   5. Calling the same contracted helper `q_observe(p)` directly certifies
//!   `AnalysisStatus::Safe` with certificate recheck.
//!   6. Calling a rule 13y direct-invocation wrapper (`invoke_direct(cb, p)`
//!   calling `cb(p)` directly) with `q_observe` certifies
//!   `AnalysisStatus::Safe` with certificate recheck.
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

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, no plain `long` at
// contract positions, no `typedef enum`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef void (*cb_fn)(void *);
struct cb_map {
    cb_fn cb;
};
void *q_alloc(void);
void q_free(void *p);
void q_observe(void *p);
";

const BASE_CONTRACTS_TEXT: &str = "\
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

extern fn q_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

const WRAPPER_CONTRACTS_TEXT: &str = "\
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

extern fn q_observe(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};

extern fn invoke_via_frame_map(cb: fnptr, p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(p);
    ensures normal resource_callback_invoked(cb, p);
    ensures normal resource_return_none();
};

extern fn invoke_direct(cb: fnptr, p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(p);
    ensures normal resource_callback_invoked(cb, p);
    ensures normal resource_return_none();
};
";

fn load_contracts(text: &str) -> ResourceContracts {
    let files = BTreeMap::from([(
        "callback_stored_in_frame_map.qv".to_owned(),
        text.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("synthetic .qv resource contracts load")
}

fn base_contracts() -> ResourceContracts {
    load_contracts(BASE_CONTRACTS_TEXT)
}

fn wrapper_contracts() -> ResourceContracts {
    load_contracts(WRAPPER_CONTRACTS_TEXT)
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent callback-stored-in-frame-map test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct SubjectRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl SubjectRun {
    fn has_unsupported_refusal(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Unsupported { .. }))
    }

    fn has_unsupported_containing(&self, needle: &str) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(
                kind,
                LegacyDiagnosticKind::Unsupported { description } if description.contains(needle)
            )
        })
    }
}

fn run_subject(source: &str, contracts: &ResourceContracts) -> SubjectRun {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        contracts,
        "contracts: the case's own set",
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
    let summary = summary.unwrap_or_else(|| panic!("program summary projected: {outcome:?}"));
    let subject = summary
        .functions
        .get("subject")
        .unwrap_or_else(|| panic!("`subject` projected: {outcome:?}"));
    SubjectRun {
        status: subject.status,
        diagnostics: subject
            .diagnostics
            .iter()
            .map(|diagnostic| diagnostic.kind.clone())
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// 1. Negative fail-closed controls: mutable frame-local struct map initializer
// ---------------------------------------------------------------------------

#[test]
fn mutable_frame_struct_map_without_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "positional struct initializer",
            "void subject(void *p) {\n    struct cb_map map = { q_observe };\n    map.cb(p);\n}",
        ),
        (
            "designated struct initializer",
            "void subject(void *p) {\n    struct cb_map map = { .cb = q_observe };\n    map.cb(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} without tracked allocation must stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_refusal(),
            "{label} must record an unsupported refusal: {run:?}"
        );
    }
}

#[test]
fn mutable_frame_struct_map_with_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "positional struct initializer",
            "void subject(void) {\n    void *p = q_alloc();\n    struct cb_map map = { q_observe };\n    map.cb(p);\n    q_free(p);\n}",
        ),
        (
            "designated struct initializer",
            "void subject(void) {\n    void *p = q_alloc();\n    struct cb_map map = { .cb = q_observe };\n    map.cb(p);\n    q_free(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} with tracked allocation must stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_refusal(),
            "{label} must record an unsupported refusal: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Negative fail-closed controls: mutable frame-local array map initializer
// ---------------------------------------------------------------------------

#[test]
fn mutable_frame_array_map_without_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "array map dynamic index",
            "void subject(int i, void *p) {\n    struct cb_map maps[2] = { { q_observe }, { q_observe } };\n    maps[i].cb(p);\n}",
        ),
        (
            "array map literal index",
            "void subject(void *p) {\n    struct cb_map maps[2] = { { q_observe }, { q_observe } };\n    maps[0].cb(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} without tracked allocation must stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_refusal(),
            "{label} must record an unsupported refusal: {run:?}"
        );
    }
}

#[test]
fn mutable_frame_array_map_with_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "array map dynamic index",
            "void subject(int i) {\n    void *p = q_alloc();\n    struct cb_map maps[2] = { { q_observe }, { q_observe } };\n    maps[i].cb(p);\n    q_free(p);\n}",
        ),
        (
            "array map literal index",
            "void subject(void) {\n    void *p = q_alloc();\n    struct cb_map maps[2] = { { q_observe }, { q_observe } };\n    maps[0].cb(p);\n    q_free(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} with tracked allocation must stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_refusal(),
            "{label} must record an unsupported refusal: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Negative fail-closed controls: callback formal stored in frame map
// ---------------------------------------------------------------------------

#[test]
fn formal_callback_stored_in_frame_map_without_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "mutable struct map with formal callback",
            "void subject(cb_fn cb, void *p) {\n    struct cb_map map = { cb };\n    map.cb(p);\n}",
        ),
        (
            "const struct map with formal callback",
            "void subject(cb_fn cb, void *p) {\n    const struct cb_map map = { cb };\n    map.cb(p);\n}",
        ),
        (
            "const array map with formal callback",
            "void subject(cb_fn cb, int i, void *p) {\n    const struct cb_map maps[2] = { { cb }, { q_observe } };\n    maps[i].cb(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} without tracked allocation must stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_refusal(),
            "{label} must record an unsupported refusal: {run:?}"
        );
    }
}

#[test]
fn formal_callback_stored_in_frame_map_with_tracked_alloc_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "mutable struct map with formal callback",
            "void subject(cb_fn cb) {\n    void *p = q_alloc();\n    struct cb_map map = { cb };\n    map.cb(p);\n    q_free(p);\n}",
        ),
        (
            "const struct map with formal callback",
            "void subject(cb_fn cb) {\n    void *p = q_alloc();\n    const struct cb_map map = { cb };\n    map.cb(p);\n    q_free(p);\n}",
        ),
        (
            "const array map with formal callback",
            "void subject(cb_fn cb, int i) {\n    void *p = q_alloc();\n    const struct cb_map maps[2] = { { cb }, { q_observe } };\n    maps[i].cb(p);\n    q_free(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} with tracked allocation must stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_refusal(),
            "{label} must record an unsupported refusal: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Negative fail-closed controls: rule 13y withdrawal on frame-map wrapper
// ---------------------------------------------------------------------------

#[test]
fn rule_13y_withdraws_invoked_clause_when_body_stores_cb_in_frame_map() {
    if !clang_available() {
        return;
    }
    let contracts = wrapper_contracts();
    for (label, source) in [
        (
            "mutable frame-map wrapper without tracked alloc",
            "\
void invoke_via_frame_map(cb_fn cb, void *p) {
    struct cb_map map = { cb };
    map.cb(p);
}
void subject(void *p) {
    invoke_via_frame_map(q_observe, p);
}",
        ),
        (
            "const frame-map wrapper with tracked alloc",
            "\
void invoke_via_frame_map(cb_fn cb, void *p) {
    const struct cb_map map = { cb };
    map.cb(p);
}
void subject(void) {
    void *p = q_alloc();
    invoke_via_frame_map(q_observe, p);
    q_free(p);
}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Unknown,
            "{label} must be withdrawn and stay Unknown: {run:?}"
        );
        assert!(
            run.has_unsupported_containing("callback-withdrawn"),
            "{label} must report callback-withdrawn: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Positive controls: direct contracted call certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn direct_contracted_helper_call_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = base_contracts();
    for (label, source) in [
        (
            "direct call without tracked alloc",
            "void subject(void *p) {\n    q_observe(p);\n}",
        ),
        (
            "direct call with tracked alloc",
            "void subject(void) {\n    void *p = q_alloc();\n    q_observe(p);\n    q_free(p);\n}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "{label} must certify Safe: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 6. Positive controls: direct invocation wrapper validates under rule 13y
// ---------------------------------------------------------------------------

#[test]
fn direct_invocation_wrapper_validates_and_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = wrapper_contracts();
    for (label, source) in [
        (
            "direct wrapper without tracked alloc",
            "\
void invoke_direct(cb_fn cb, void *p) {
    cb(p);
}
void subject(void *p) {
    invoke_direct(q_observe, p);
}",
        ),
        (
            "direct wrapper with tracked alloc",
            "\
void invoke_direct(cb_fn cb, void *p) {
    cb(p);
}
void subject(void) {
    void *p = q_alloc();
    invoke_direct(q_observe, p);
    q_free(p);
}",
        ),
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(
            run.status,
            AnalysisStatus::Safe,
            "{label} must validate under rule 13y and certify Safe: {run:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/callback_stored_in_frame_map.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "callback_stored_in_frame_map",
        "subject",
        "callback_stored_in_frame_map",
        &verdict_lock::canonical_contracts_sha256(&[
            ("callback_stored_in_frame_map.qv", BASE_CONTRACTS_TEXT),
            (
                "callback_stored_in_frame_map.wrapper_contracts_text.qv",
                WRAPPER_CONTRACTS_TEXT,
            ),
        ]),
        &[
            (
                "mutable_frame_struct_map_without_tracked_alloc_stays_unknown",
                mutable_frame_struct_map_without_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "mutable_frame_struct_map_with_tracked_alloc_stays_unknown",
                mutable_frame_struct_map_with_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "mutable_frame_array_map_without_tracked_alloc_stays_unknown",
                mutable_frame_array_map_without_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "mutable_frame_array_map_with_tracked_alloc_stays_unknown",
                mutable_frame_array_map_with_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "formal_callback_stored_in_frame_map_without_tracked_alloc_stays_unknown",
                formal_callback_stored_in_frame_map_without_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "formal_callback_stored_in_frame_map_with_tracked_alloc_stays_unknown",
                formal_callback_stored_in_frame_map_with_tracked_alloc_stays_unknown as fn(),
            ),
            (
                "rule_13y_withdraws_invoked_clause_when_body_stores_cb_in_frame_map",
                rule_13y_withdraws_invoked_clause_when_body_stores_cb_in_frame_map as fn(),
            ),
            (
                "direct_contracted_helper_call_certifies_safe",
                direct_contracted_helper_call_certifies_safe as fn(),
            ),
            (
                "direct_invocation_wrapper_validates_and_certifies_safe",
                direct_invocation_wrapper_validates_and_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callback_stored_in_frame_map.verdicts.lock"
    ));
}
