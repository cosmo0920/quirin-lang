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

//! Card `CTX-C5-INTERIOR-RESULT-MODE`:
//! fail-closed custody conformance for `resource_return_interior` (borrowed
//! elements or members returned from a held container/element), matching
//! `QCore.CtxInteriorResultMode`.
//!
//! Negative fail-closed controls (all stay non-`Safe`, never `Safe`):
//! 1. Freeing a `resource_return_interior` result directly (`q_free` or
//!    `ctx_destroy`), or freeing an alias or chained interior member of it,
//!    reports `LegacyDiagnosticKind::InvalidRelease` and stays
//!    `AnalysisStatus::Unsafe`.
//! 2. Freeing a `resource_return_interior` result derived from a borrowed
//!    formal parameter stays `AnalysisStatus::Unknown` (`UnknownAlias`).
//! 3. Passing a `resource_return_interior` result to an ownership-consuming
//!    callee stays `AnalysisStatus::Unknown` (`UnknownAlias`).
//! 4. Using a `resource_return_interior` result (via a borrowed callee, a
//!    chained interior projection, an indirect scalar dereference, or a
//!    release call) after freeing the parent container reports
//!    `LegacyDiagnosticKind::UseAfterRelease` and stays
//!    `AnalysisStatus::Unsafe`.
//! 5. Borrowing a `resource_return_interior` result and omitting the parent's
//!    release reports `LegacyDiagnosticKind::Leak` and stays
//!    `AnalysisStatus::Unsafe`.
//!
//! Positive controls (certify `AnalysisStatus::Safe` and pass certificate
//! recheck):
//! 6. Borrowing a `resource_return_interior` result while the parent is live,
//!    using it via a borrowed callee, and then freeing the parent container.
//! 7. Chained `resource_return_interior` projection (`ctx_get_head` ->
//!    `ctx_get_member`) while the parent is live, using the inner member, and
//!    then freeing the parent container.
//! 8. Discarding a `resource_return_interior` result while the parent is live,
//!    and then freeing the parent container.
//! 9. Borrowing a `resource_return_interior` result from a formal parameter
//!    and using it in a borrowed position without freeing it.
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` rather than
//! `size_t`/`unsigned long`, no plain `long` at contract positions, no
//! `typedef enum`, no `#include`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CTX-C5-INTERIOR-RESULT-MODE test: {reason}");
            false
        }
    }
}

const CONTRACTS_QV: &str = "\
module contract;

extern fn ctx_create() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn ctx_destroy(c: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(c, nullable);
    ensures normal resource_return_none();
};

extern fn ctx_get_head(c: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_return_interior(c, nullable);
};

extern fn ctx_get_member(elem: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(elem);
    ensures normal resource_return_interior(elem, nonnull);
};

extern fn ctx_get_bytes(c: ptr<mut, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(c);
    ensures normal resource_return_interior(c, nullable);
};

extern fn ctx_use_member(m: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(m);
    ensures normal resource_return_none();
};

extern fn ctx_consume_owned(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_consumed(p, nullable);
    ensures normal resource_return_none();
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: no `size_t`/`unsigned long`/`long`, no `typedef enum`,
// no `#include`.
const DECLARATIONS: &str = "\
void *ctx_create(void);
void ctx_destroy(void *c);
void *ctx_get_head(void *c);
void *ctx_get_member(void *elem);
char *ctx_get_bytes(void *c);
void ctx_use_member(void *m);
void ctx_consume_owned(void *p);
void q_free(void *p);
";

fn contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "ctx_interior_result_mode.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("synthetic ctx_interior_result_mode.qv contracts load")
}

fn analyze_entry(entry: &str, body: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let contracts = contracts();
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &contracts,
        &format!("entry: {entry}"),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate)
            .expect("a Safe result carries a certificate that rechecks");
    }
    let summary = match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial
            .as_ref()
            .expect("Unknown result carries a partial summary"),
    };
    summary
        .functions
        .get(entry)
        .cloned()
        .unwrap_or_else(|| panic!("no summary row for `{entry}`: {outcome:?}"))
}

/// Negative control 1: freeing a `resource_return_interior` result (directly,
/// via an alias, or via a chained interior member) while the parent is live
/// must report `InvalidRelease` and stay `Unsafe` (never `Safe`).
#[test]
fn freeing_interior_result_while_parent_live_stays_unsafe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "direct q_free on interior element",
            "void subject(void) {\n\
                 void *c = ctx_create();\n\
                 if (!c) return;\n\
                 void *elem = ctx_get_head(c);\n\
                 if (elem) {\n\
                     q_free(elem);\n\
                 }\n\
                 ctx_destroy(c);\n\
             }",
        ),
        (
            "direct ctx_destroy on interior element",
            "void subject(void) {\n\
                 void *c = ctx_create();\n\
                 if (!c) return;\n\
                 void *elem = ctx_get_head(c);\n\
                 if (elem) {\n\
                     ctx_destroy(elem);\n\
                 }\n\
                 ctx_destroy(c);\n\
             }",
        ),
        (
            "q_free on alias of interior element",
            "void subject(void) {\n\
                 void *c = ctx_create();\n\
                 if (!c) return;\n\
                 void *elem = ctx_get_head(c);\n\
                 void *alias = elem;\n\
                 if (alias) {\n\
                     q_free(alias);\n\
                 }\n\
                 ctx_destroy(c);\n\
             }",
        ),
        (
            "q_free on chained interior member",
            "void subject(void) {\n\
                 void *c = ctx_create();\n\
                 if (!c) return;\n\
                 void *elem = ctx_get_head(c);\n\
                 if (elem) {\n\
                     void *m = ctx_get_member(elem);\n\
                     q_free(m);\n\
                 }\n\
                 ctx_destroy(c);\n\
             }",
        ),
    ] {
        let row = analyze_entry("subject", body);
        assert_ne!(
            row.status,
            AnalysisStatus::Safe,
            "{label}: freeing interior result must never certify Safe: {:?}",
            row.diagnostics
        );
        assert_eq!(
            row.status,
            AnalysisStatus::Unsafe,
            "{label}: expected Unsafe for invalid release of interior result: {:?}",
            row.diagnostics
        );
        assert!(
            row.diagnostics
                .iter()
                .any(|d| matches!(d.kind, LegacyDiagnosticKind::InvalidRelease { .. })),
            "{label}: expected InvalidRelease diagnostic, got {:?}",
            row.diagnostics
        );
    }
}

/// Negative control 2: freeing a `resource_return_interior` result derived
/// from a borrowed formal parameter must stay non-`Safe` (`Unknown`).
#[test]
fn freeing_interior_result_of_formal_parent_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void *c) {
    void *elem = ctx_get_head(c);
    if (elem) {
        q_free(elem);
    }
}";
    let row = analyze_entry("subject", body);
    assert_ne!(
        row.status,
        AnalysisStatus::Safe,
        "freeing interior result of formal parent must never certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        !row.diagnostics.is_empty(),
        "expected refusal diagnostic when freeing interior result of formal parent"
    );
}

/// Negative control 3: passing a `resource_return_interior` result to an
/// ownership-consuming sink must stay non-`Safe` (`Unknown`).
#[test]
fn consuming_interior_result_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void) {
    void *c = ctx_create();
    if (!c) return;
    void *elem = ctx_get_head(c);
    if (elem) {
        ctx_consume_owned(elem);
    }
    ctx_destroy(c);
}";
    let row = analyze_entry("subject", body);
    assert_ne!(
        row.status,
        AnalysisStatus::Safe,
        "consuming interior result must never certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UnknownAlias { .. })),
        "expected UnknownAlias diagnostic when consuming interior result, got {:?}",
        row.diagnostics
    );
}

/// Negative control 4: using a `resource_return_interior` result (borrowed
/// callee, chained interior projection, indirect scalar dereference, or
/// release) after freeing the parent container must report `UseAfterRelease`
/// and stay `Unsafe` (never `Safe`).
#[test]
fn using_interior_result_after_parent_free_stays_unsafe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "borrowed call on interior element after parent destroy",
            "void subject(void) {\n\
                 void *c = ctx_create();\n\
                 if (!c) return;\n\
                 void *elem = ctx_get_head(c);\n\
                 ctx_destroy(c);\n\
                 if (elem) {\n\
                     ctx_use_member(elem);\n\
                 }\n\
             }",
        ),
        (
            "borrowed call on chained interior member after parent destroy",
            "void subject(void) {\n\
                 void *c = ctx_create();\n\
                 if (!c) return;\n\
                 void *elem = ctx_get_head(c);\n\
                 if (!elem) {\n\
                     ctx_destroy(c);\n\
                     return;\n\
                 }\n\
                 void *m = ctx_get_member(elem);\n\
                 ctx_destroy(c);\n\
                 ctx_use_member(m);\n\
             }",
        ),
        (
            "indirect scalar dereference of interior bytes after parent destroy",
            "int subject(void) {\n\
                 void *c = ctx_create();\n\
                 if (!c) return 0;\n\
                 char *b = ctx_get_bytes(c);\n\
                 if (!b) {\n\
                     ctx_destroy(c);\n\
                     return 0;\n\
                 }\n\
                 ctx_destroy(c);\n\
                 return (int)(*b);\n\
             }",
        ),
        (
            "q_free on interior element after parent destroy",
            "void subject(void) {\n\
                 void *c = ctx_create();\n\
                 if (!c) return;\n\
                 void *elem = ctx_get_head(c);\n\
                 ctx_destroy(c);\n\
                 if (elem) {\n\
                     q_free(elem);\n\
                 }\n\
             }",
        ),
    ] {
        let row = analyze_entry("subject", body);
        assert_ne!(
            row.status,
            AnalysisStatus::Safe,
            "{label}: using interior result after parent free must never certify Safe: {:?}",
            row.diagnostics
        );
        assert_eq!(
            row.status,
            AnalysisStatus::Unsafe,
            "{label}: expected Unsafe for use after parent free: {:?}",
            row.diagnostics
        );
        assert!(
            row.diagnostics
                .iter()
                .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterRelease { .. })),
            "{label}: expected UseAfterRelease diagnostic, got {:?}",
            row.diagnostics
        );
    }
}

/// Negative control 5: borrowing a `resource_return_interior` result and
/// omitting the parent's release must report `Leak` and stay `Unsafe`.
#[test]
fn borrowing_interior_result_without_freeing_parent_leaks() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void) {
    void *c = ctx_create();
    if (!c) return;
    void *elem = ctx_get_head(c);
    if (elem) {
        ctx_use_member(elem);
    }
}";
    let row = analyze_entry("subject", body);
    assert_ne!(
        row.status,
        AnalysisStatus::Safe,
        "leaking parent after interior borrow must never certify Safe: {:?}",
        row.diagnostics
    );
    assert_eq!(
        row.status,
        AnalysisStatus::Unsafe,
        "expected Unsafe for parent resource leak: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got {:?}",
        row.diagnostics
    );
}

/// Positive control 6: borrowing a `resource_return_interior` result while the
/// parent is live, using it, and then freeing the parent certifies `Safe` and
/// passes certificate recheck.
#[test]
fn positive_control_borrow_interior_while_parent_live_then_free_parent_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void) {
    void *c = ctx_create();
    if (!c) return;
    void *elem = ctx_get_head(c);
    if (elem) {
        ctx_use_member(elem);
    }
    ctx_destroy(c);
}";
    let row = analyze_entry("subject", body);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "borrowed use of interior result while parent is live then freeing parent must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Positive control 7: chained `resource_return_interior` projection while the
/// parent is live, using the inner member, and then freeing the parent
/// certifies `Safe` and passes certificate recheck.
#[test]
fn positive_control_chained_interior_borrow_while_parent_live_then_free_parent_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void) {
    void *c = ctx_create();
    if (!c) return;
    void *elem = ctx_get_head(c);
    if (elem) {
        void *m = ctx_get_member(elem);
        ctx_use_member(m);
    }
    ctx_destroy(c);
}";
    let row = analyze_entry("subject", body);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "chained interior borrow while parent is live then freeing parent must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Positive control 8: discarding a `resource_return_interior` result while
/// the parent is live and then freeing the parent certifies `Safe` and passes
/// certificate recheck.
#[test]
fn positive_control_discard_interior_result_then_free_parent_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void) {
    void *c = ctx_create();
    if (!c) return;
    ctx_get_head(c);
    ctx_destroy(c);
}";
    let row = analyze_entry("subject", body);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "discarding interior result then freeing parent must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Positive control 9: borrowing a `resource_return_interior` result from a
/// formal parameter and using it in a borrowed position without freeing it
/// certifies `Safe` and passes certificate recheck.
#[test]
fn positive_control_borrow_interior_of_formal_parent_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void *c) {
    void *elem = ctx_get_head(c);
    if (elem) {
        ctx_use_member(elem);
    }
}";
    let row = analyze_entry("subject", body);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "borrowing interior result of formal parent without freeing must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/ctx_interior_result_mode.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("ctx_interior_result_mode","per-case","ctx_interior_result_mode",&verdict_lock::canonical_contracts_sha256(&[("ctx_interior_result_mode.qv", CONTRACTS_QV)]),&[("freeing_interior_result_while_parent_live_stays_unsafe", freeing_interior_result_while_parent_live_stays_unsafe as fn()),("freeing_interior_result_of_formal_parent_stays_non_safe", freeing_interior_result_of_formal_parent_stays_non_safe as fn()),("consuming_interior_result_stays_non_safe", consuming_interior_result_stays_non_safe as fn()),("using_interior_result_after_parent_free_stays_unsafe", using_interior_result_after_parent_free_stays_unsafe as fn()),("borrowing_interior_result_without_freeing_parent_leaks", borrowing_interior_result_without_freeing_parent_leaks as fn()),("positive_control_borrow_interior_while_parent_live_then_free_parent_certifies_safe", positive_control_borrow_interior_while_parent_live_then_free_parent_certifies_safe as fn()),("positive_control_chained_interior_borrow_while_parent_live_then_free_parent_certifies_safe", positive_control_chained_interior_borrow_while_parent_live_then_free_parent_certifies_safe as fn()),("positive_control_discard_interior_result_then_free_parent_certifies_safe", positive_control_discard_interior_result_then_free_parent_certifies_safe as fn()),("positive_control_borrow_interior_of_formal_parent_certifies_safe", positive_control_borrow_interior_of_formal_parent_certifies_safe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ctx_interior_result_mode.verdicts.lock"));
}
