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

//! Card `CTX-C7-TLS-TEARDOWN-PREMISE`:
//! fail-closed conformance controls for storing owned allocations into
//! thread-local storage (`_Thread_local` / `__thread`) without a proven
//! `P-TLS-TEARDOWN` premise.
//!
//! Negative fail-closed controls:
//! 1. Storing `q_alloc(8)` into a `_Thread_local void *tls_slot;` (file-scope
//!    external, file-scope `static`, GNU `__thread`, or block-scope `static`)
//!    without freeing it — either via a local variable or directly from the
//!    call — stays non-`Safe` (`Unknown`, never `Safe`).
//! 2. Overwriting `_Thread_local void *tls_slot;` with a second allocation
//!    without freeing the previous value stays non-`Safe` (never `Safe`),
//!    whether or not the second allocation is freed.
//! 3. Storing `q_alloc(8)` into `_Thread_local void *tls_slot;` and then
//!    freeing the local pointer stays non-`Safe` (`Unknown`, never `Safe`),
//!    preventing a dangling TLS pointer from certifying `Safe`.
//! 4. Storing `q_alloc(8)` into a field of a `_Thread_local` struct
//!    (`tls_ctx.slot = p;`) stays non-`Safe` (never `Safe`).
//! 5. Reading `_Thread_local void *tls_slot;` and freeing the value without a
//!    proven TLS teardown premise refuses fail-closed (`Unknown`, never `Safe`).
//!
//! Positive controls:
//! 6. Local scoped `void *p = q_alloc(8); if (p) q_free(p);` certifies
//!    `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`.
//! 7. A pure custody-free read of `_Thread_local void *tls_slot;`
//!    (`void *c = tls_slot; return c;`, gateway rule 54) certifies
//!    `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`.
//!
//! Lean parity: `QCore.CtxTlsTeardownPremise`
//! (`proof/AuditCtxTlsTeardownPremise.lean`).
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` rather than
//! `size_t`/`unsigned long`, no plain `long` at contract positions, no
//! `typedef enum`, no `#include`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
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

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain
// `long`/`unsigned long` at contract positions, no `typedef enum`, no
// `#include`.
const HEADERS: &str = "\
extern void *q_alloc(__SIZE_TYPE__ n);
extern void q_free(void *p);
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CTX-C7-TLS-TEARDOWN-PREMISE test: {reason}");
            false
        }
    }
}

fn load_contracts(entries: &[(&str, &str)]) -> ResourceContracts {
    let sources: BTreeMap<String, String> = entries
        .iter()
        .map(|(name, text)| ((*name).to_owned(), (*text).to_owned()))
        .collect();
    load_resource_contract_sources(&sources).expect("test .qv contract modules load")
}

#[derive(Debug)]
struct Run {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn run_subject(source: &str, contracts: &ResourceContracts) -> Run {
    let text = format!("{HEADERS}\n{source}\n");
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

/// Negative fail-closed control 1: storing `q_alloc(8)` into a `_Thread_local`
/// (or `__thread`) pointer slot without freeing it stays non-`Safe`, whether
/// file-scope external, file-scope `static`, block-scope `static`, or direct
/// call assignment.
#[test]
fn storing_owned_alloc_into_tls_slot_without_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "_Thread_local void *tls_slot; \
         void subject(void) { void *p = q_alloc(8); if (!p) return; tls_slot = p; }",
        "static _Thread_local void *tls_slot; \
         void subject(void) { void *p = q_alloc(8); if (!p) return; tls_slot = p; }",
        "__thread void *tls_slot; \
         void subject(void) { void *p = q_alloc(8); if (!p) return; tls_slot = p; }",
        "_Thread_local void *tls_slot; \
         void subject(void) { tls_slot = q_alloc(8); }",
        "void subject(void) { static _Thread_local void *tls_slot = 0; \
         void *p = q_alloc(8); if (!p) return; tls_slot = p; }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
        assert!(
            !run.diagnostics.is_empty(),
            "refusal must carry a diagnostic for {source}: {run:?}"
        );
    }
}

/// Negative fail-closed control 2: overwriting `_Thread_local void *tls_slot;`
/// with a second allocation without freeing the previous value stays non-`Safe`,
/// whether or not the second allocation is freed.
#[test]
fn overwriting_tls_slot_without_freeing_previous_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "_Thread_local void *tls_slot; \
         void subject(void) { \
             void *a = q_alloc(8); if (!a) return; tls_slot = a; \
             void *b = q_alloc(8); if (!b) return; tls_slot = b; \
         }",
        "_Thread_local void *tls_slot; \
         void subject(void) { \
             void *a = q_alloc(8); if (!a) return; tls_slot = a; \
             void *b = q_alloc(8); if (!b) return; tls_slot = b; q_free(b); \
         }",
        "static _Thread_local void *tls_slot; \
         void subject(void) { \
             tls_slot = q_alloc(8); \
             tls_slot = q_alloc(8); \
         }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
        assert!(
            !run.diagnostics.is_empty(),
            "overwrite refusal must carry a diagnostic for {source}: {run:?}"
        );
    }
}

/// Negative fail-closed control 3: storing `q_alloc(8)` into `_Thread_local`
/// and then freeing the local pointer still stays non-`Safe`, preventing a
/// dangling TLS pointer from certifying `Safe`.
#[test]
fn storing_owned_alloc_into_tls_slot_then_freeing_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "_Thread_local void *tls_slot; \
         void subject(void) { void *p = q_alloc(8); if (!p) return; tls_slot = p; q_free(p); }",
        "void subject(void) { static _Thread_local void *tls_slot = 0; \
         void *p = q_alloc(8); if (!p) return; tls_slot = p; q_free(p); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Negative fail-closed control 4: storing `q_alloc(8)` into a field of a
/// `_Thread_local` record stays non-`Safe`.
#[test]
fn storing_owned_alloc_into_tls_record_field_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    let source = "struct tls_ctx { void *slot; }; \
                  _Thread_local struct tls_ctx g_tls; \
                  void subject(void) { void *p = q_alloc(8); if (!p) return; g_tls.slot = p; }";
    let run = run_subject(source, &contracts);
    assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Negative fail-closed control 5: reading a `_Thread_local` pointer and
/// calling `q_free` on it without a proven teardown premise stays `Unknown`
/// (never `Safe`).
#[test]
fn freeing_tls_slot_read_without_teardown_premise_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "_Thread_local void *tls_slot; \
         void subject(void) { void *p = tls_slot; if (p) { q_free(p); } }",
        "_Thread_local void *tls_slot; \
         void subject(void) { if (tls_slot) { q_free(tls_slot); } }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
    }
}

/// Positive control 1: local scoped `q_alloc(8)` + `q_free(p)` certifies `Safe`
/// and passes `check_legacy_safety_certificate`.
#[test]
fn local_scoped_alloc_and_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    let source = "void subject(void) { void *p = q_alloc(8); if (p) { q_free(p); } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Positive control 2: a pure custody-free read of `_Thread_local void *tls_slot;`
/// (gateway rule 54) certifies `Safe` and passes `check_legacy_safety_certificate`.
#[test]
fn custody_free_tls_read_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    let source = "_Thread_local void *tls_slot; \
                  void *subject(void) { void *c = tls_slot; return c; }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Every case above, replayed and pinned by
/// `locks/ctx_tls_teardown_premise.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ctx_tls_teardown_premise",
        "subject",
        "ctx_tls_teardown_premise",
        &verdict_lock::canonical_contracts_sha256(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]),
        &[
            (
                "storing_owned_alloc_into_tls_slot_without_free_stays_non_safe",
                storing_owned_alloc_into_tls_slot_without_free_stays_non_safe as fn(),
            ),
            (
                "overwriting_tls_slot_without_freeing_previous_stays_non_safe",
                overwriting_tls_slot_without_freeing_previous_stays_non_safe as fn(),
            ),
            (
                "storing_owned_alloc_into_tls_slot_then_freeing_stays_non_safe",
                storing_owned_alloc_into_tls_slot_then_freeing_stays_non_safe as fn(),
            ),
            (
                "storing_owned_alloc_into_tls_record_field_stays_non_safe",
                storing_owned_alloc_into_tls_record_field_stays_non_safe as fn(),
            ),
            (
                "freeing_tls_slot_read_without_teardown_premise_stays_unknown",
                freeing_tls_slot_read_without_teardown_premise_stays_unknown as fn(),
            ),
            (
                "local_scoped_alloc_and_free_certifies_safe",
                local_scoped_alloc_and_free_certifies_safe as fn(),
            ),
            (
                "custody_free_tls_read_certifies_safe",
                custody_free_tls_read_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ctx_tls_teardown_premise.verdicts.lock"));
}
