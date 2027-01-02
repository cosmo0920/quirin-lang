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

//! Card **CG25-KINDED-WRAPPER-RESULTS**: conformance suite for the fail-closed
//! boundary on wrapper functions returning possibly-NULL kinded handles
//! (`legacy_summary.rs::propose_result`, `result_matches`, and kinded custody).
//!
//! Negative fail-closed controls:
//! - uncontracted external wrapper returning a kinded handle
//!   (`void *h = wrap_open(); if (h) kind_close(h);`, or `q_free(h)`, or
//!   unreleased) stays `Unknown` (never `Safe`);
//! - uncontracted local wrapper returning a possibly-NULL kinded handle stays
//!   `Unknown` (inferred summaries stay heap-only under `propose_result`);
//! - releasing a declared kinded handle with the wrong destructor (`q_free(h)`
//!   instead of `kind_close(h)`, or `kind_close(f)` on a `stream`) is `Unsafe`
//!   with `KindMismatchedRelease`;
//! - leaking a declared nullable kinded handle is `Unsafe` with `Leak`;
//! - releasing a declared nullable kinded handle without a NULL check stays
//!   non-`Safe` (`Unknown`).
//!
//! Positive controls:
//! - declared nullable kinded acquisition with NULL check and matching kinded
//!   destructor certifies `Safe` with certificate recheck.
//!
//! Every fixture is LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic test assumptions.
//! Lean parity: `QCore.KindedWrapperResults` (`proof/AuditKindedWrapperResults.lean`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, ResourceKind,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: use `__SIZE_TYPE__` instead of plain `unsigned long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t size);
void q_free(void *p);
void *kind_open(const char *path);
int kind_close(void *h);
void *stream_open(const char *path);
int stream_close(void *f);
void q_noop(void *p, size_t n);
void *wrap_open(void);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_alloc(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};

extern fn kind_open(path: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(dynamic_library);
};

extern fn kind_close(h: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(h, nonnull);
    ensures normal resource_kind(h, dynamic_library);
    ensures normal resource_return_none();
};

extern fn stream_open(path: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(stream);
};

extern fn stream_close(f: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(f, nonnull);
    ensures normal resource_kind(f, stream);
    ensures normal resource_return_none();
};

extern fn q_noop(p: ptr<mut, u8>, n: usize) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "kinded_wrapper_results.qcore".to_owned(),
        CONTRACTS_TEXT.to_owned(),
    )]);
    load_resource_contract_sources(&files).expect("CG25 kinded-wrapper-results contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CG25-KINDED-WRAPPER-RESULTS test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn has(&self, pred: impl Fn(&LegacyDiagnosticKind) -> bool) -> bool {
        self.diagnostics.iter().any(pred)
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
            diagnostics: vec![LegacyDiagnosticKind::Unsupported {
                description: reason,
            }],
        };
    };
    Run {
        status: result.status,
        diagnostics: result.diagnostics.iter().map(|d| d.kind.clone()).collect(),
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls
// ---------------------------------------------------------------------------

/// An uncontracted external wrapper returning a kinded handle must stay
/// fail-closed (`Unknown`), never `Safe`, whether the caller closes it with
/// `kind_close`, frees it with `q_free`, or forgets to release it.
#[test]
fn uncontracted_external_wrapper_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *h = wrap_open(); if (h) kind_close(h); }",
        "void subject(void) { void *h = wrap_open(); if (h) q_free(h); }",
        "void subject(void) { void *h = wrap_open(); (void)h; }",
    ] {
        let res = run_subject(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "uncontracted external wrapper must stay Unknown: {source}\n{res:?}"
        );
    }
}

/// An uncontracted local wrapper returning a possibly-NULL kinded handle must
/// stay fail-closed (`Unknown`), both for the wrapper itself and for a caller
/// that invokes it without a declared kinded contract.
#[test]
fn uncontracted_local_kinded_wrapper_stays_unknown() {
    if !clang_available() {
        return;
    }
    for source in [
        "void *subject(void) { void *h = kind_open(\"lib.so\"); if (!h) q_noop(0, 0); return h; }",
        "void *subject(void) { void *h = kind_open(\"lib.so\"); return h; }",
        "static void *local_wrap(void) { void *h = kind_open(\"lib.so\"); if (!h) return 0; return h; } \
         void subject(void) { void *h = local_wrap(); if (h) kind_close(h); }",
    ] {
        let res = run_subject(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unknown,
            "uncontracted local kinded wrapper must stay Unknown: {source}\n{res:?}"
        );
    }
}

/// Releasing a declared kinded handle with the wrong destructor (`q_free(h)`
/// instead of `kind_close(h)` or `stream_close(f)`, or `kind_close(f)` on a
/// `stream`) must be `Unsafe` with `KindMismatchedRelease`.
#[test]
fn mismatched_destructor_on_kinded_handle_is_unsafe() {
    if !clang_available() {
        return;
    }
    for (source, expected_acquired, expected_released) in [
        (
            "void subject(void) { void *h = kind_open(\"lib.so\"); if (!h) return; q_free(h); }",
            ResourceKind::DynamicLibrary,
            ResourceKind::Heap,
        ),
        (
            "void subject(void) { void *f = stream_open(\"a.txt\"); if (!f) return; q_free(f); }",
            ResourceKind::Stream,
            ResourceKind::Heap,
        ),
        (
            "void subject(void) { void *f = stream_open(\"a.txt\"); if (!f) return; kind_close(f); }",
            ResourceKind::Stream,
            ResourceKind::DynamicLibrary,
        ),
    ] {
        let res = run_subject(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unsafe,
            "mismatched destructor must be Unsafe: {source}\n{res:?}"
        );
        assert!(
            res.has(|k| matches!(
                k,
                LegacyDiagnosticKind::KindMismatchedRelease {
                    acquired,
                    released,
                    ..
                } if *acquired == expected_acquired && *released == expected_released
            )),
            "expected KindMismatchedRelease({expected_acquired:?} <- {expected_released:?}): {source}\n{res:?}"
        );
    }
}

/// Leaking a declared nullable kinded handle without releasing it must be
/// `Unsafe` with `Leak`.
#[test]
fn leaking_nullable_kinded_handle_is_unsafe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *h = kind_open(\"lib.so\"); if (!h) return; }",
        "void subject(void) { void *f = stream_open(\"a.txt\"); if (!f) return; }",
    ] {
        let res = run_subject(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Unsafe,
            "leaking a nullable kinded handle must be Unsafe: {source}\n{res:?}"
        );
        assert!(
            res.has(|k| matches!(k, LegacyDiagnosticKind::Leak { .. })),
            "expected Leak diagnostic: {source}\n{res:?}"
        );
    }
}

/// Passing a declared nullable kinded handle directly to a `nonnull`
/// destructor without a NULL check must stay non-`Safe`.
#[test]
fn unchecked_nullable_kinded_handle_release_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *h = kind_open(\"lib.so\"); kind_close(h); }",
        "void subject(void) { void *f = stream_open(\"a.txt\"); stream_close(f); }",
    ] {
        let res = run_subject(source);
        assert_ne!(
            res.status,
            AnalysisStatus::Safe,
            "unchecked nullable kinded handle release must stay non-Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls
// ---------------------------------------------------------------------------

/// Declared nullable kinded acquisition with NULL check and matching kinded
/// destructor certifies `Safe` with certificate recheck.
#[test]
fn declared_nullable_kinded_handle_checked_and_matched_certifies_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *h = kind_open(\"lib.so\"); if (!h) return; kind_close(h); }",
        "void subject(void) { void *h = kind_open(\"lib.so\"); if (h) { kind_close(h); } }",
        "void subject(void) { void *f = stream_open(\"a.txt\"); if (!f) return; stream_close(f); }",
        "void subject(void) { void *f = stream_open(\"a.txt\"); if (f) { stream_close(f); } }",
    ] {
        let res = run_subject(source);
        assert_eq!(
            res.status,
            AnalysisStatus::Safe,
            "declared nullable kinded handle with NULL check and matched destructor must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/kinded_wrapper_results.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "kinded_wrapper_results",
        "subject",
        "kinded_wrapper_results",
        &verdict_lock::canonical_contracts_sha256(&[(
            "kinded_wrapper_results.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "uncontracted_external_wrapper_stays_unknown",
                uncontracted_external_wrapper_stays_unknown as fn(),
            ),
            (
                "uncontracted_local_kinded_wrapper_stays_unknown",
                uncontracted_local_kinded_wrapper_stays_unknown as fn(),
            ),
            (
                "mismatched_destructor_on_kinded_handle_is_unsafe",
                mismatched_destructor_on_kinded_handle_is_unsafe as fn(),
            ),
            (
                "leaking_nullable_kinded_handle_is_unsafe",
                leaking_nullable_kinded_handle_is_unsafe as fn(),
            ),
            (
                "unchecked_nullable_kinded_handle_release_stays_non_safe",
                unchecked_nullable_kinded_handle_release_stays_non_safe as fn(),
            ),
            (
                "declared_nullable_kinded_handle_checked_and_matched_certifies_safe",
                declared_nullable_kinded_handle_checked_and_matched_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/kinded_wrapper_results.verdicts.lock"));
}
