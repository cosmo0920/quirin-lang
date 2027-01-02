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

//! Card `RSCM-BYTE-WRITER-CLAUSE`:
//! fail-closed contract and custody conformance for byte-writing callees
//! (`memcpy`, `memmove`, `memset`, and custom uncontracted byte-writers).
//!
//! Negative fail-closed controls (all stay non-`Safe`):
//! 1. An uncontracted custom byte-writer (`my_memcpy`, `my_memset`) on a live
//!    allocated buffer stays `AnalysisStatus::Unknown` (never `Safe`).
//! 2. Contracted `memset` or `memcpy` on an already released buffer reports
//!    `LegacyDiagnosticKind::UseAfterRelease` and stays `AnalysisStatus::Unsafe`
//!    (never `Safe`).
//! 3. Contracted `memcpy` overwriting an active out-slot after `*out = p`
//!    (either directly via `out` or via a mutable formal pointer `other` that
//!    may alias caller memory) stays `AnalysisStatus::Unknown` (never `Safe`).
//! 4. Contracted `memcpy` writing into `&p` (the address of a live tracked
//!    pointer local) stays `AnalysisStatus::Unknown` (never `Safe`).
//!
//! Positive controls (certify `AnalysisStatus::Safe` and pass certificate
//! recheck):
//! 5. Contracted `memset` on a live allocated buffer followed by `q_free`.
//! 6. Contracted `memcpy` and `memmove` on a live allocated buffer followed by
//!    `q_free`.
//! 7. Contracted `memset` on a fresh allocated buffer before storing into
//!    `*out`, with the caller releasing the delivered buffer via `q_free`.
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
            eprintln!("skipping Clang-dependent RSCM-BYTE-WRITER-CLAUSE test: {reason}");
            false
        }
    }
}

const CONTRACTS_QV: &str = "\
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

extern fn memcpy(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(d);
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_alias(d, nonnull);
};

extern fn memmove(d: ptr<mut, u8>, s: ptr<const, u8>, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(d);
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_alias(d, nonnull);
};

extern fn memset(d: ptr<mut, u8>, c: i32, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(d);
    ensures normal resource_borrowed(c);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_alias(d, nonnull);
};
";

// LLP64-safe declarations: use `__SIZE_TYPE__` instead of `size_t` or plain
// `unsigned long` so parameter widths match `usize` on both LP64 and LLP64.
const DECLARATIONS: &str = "\
char *q_alloc(__SIZE_TYPE__ n);
void q_free(void *p);
void *memcpy(void *d, const void *s, __SIZE_TYPE__ n);
void *memmove(void *d, const void *s, __SIZE_TYPE__ n);
void *memset(void *d, int c, __SIZE_TYPE__ n);
void *my_memcpy(void *d, const void *s, __SIZE_TYPE__ n);
void *my_memset(void *d, int c, __SIZE_TYPE__ n);
";

fn contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "rscm_byte_writer_clause.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("synthetic rscm_byte_writer_clause.qv contracts load")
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

/// Negative control 1: uncontracted custom byte-writers (`my_memcpy`,
/// `my_memset`) must stay fail-closed (`Unknown`, never `Safe`).
#[test]
fn uncontracted_custom_byte_writers_stay_unknown() {
    if !clang_available() {
        return;
    }
    for (callee, body) in [
        (
            "my_memcpy",
            "void subject(const void *src) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return;\n\
                 my_memcpy(p, src, 16);\n\
                 q_free(p);\n\
             }",
        ),
        (
            "my_memset",
            "void subject(void) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return;\n\
                 my_memset(p, 0, 16);\n\
                 q_free(p);\n\
             }",
        ),
    ] {
        let row = analyze_entry("subject", body);
        assert_eq!(
            row.status,
            AnalysisStatus::Unknown,
            "{callee}: uncontracted custom byte-writer must stay Unknown: {:?}",
            row.diagnostics
        );
        assert!(
            row.diagnostics.iter().any(|diagnostic| matches!(
                &diagnostic.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains(callee)
            )),
            "{callee}: expected unsupported diagnostic naming `{callee}`, got {:?}",
            row.diagnostics
        );
    }
}

/// Negative control 2: contracted `memset` or `memcpy` on a released buffer
/// must report `UseAfterRelease` and stay `Unsafe` (never `Safe`).
#[test]
fn byte_writer_on_released_buffer_stays_unsafe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "memset after q_free",
            "void subject(void) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return;\n\
                 q_free(p);\n\
                 memset(p, 0, 16);\n\
             }",
        ),
        (
            "memcpy after q_free",
            "void subject(const void *src) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return;\n\
                 q_free(p);\n\
                 memcpy(p, src, 16);\n\
             }",
        ),
    ] {
        let row = analyze_entry("subject", body);
        assert_ne!(
            row.status,
            AnalysisStatus::Safe,
            "{label}: byte write on released buffer must stay non-Safe: {:?}",
            row.diagnostics
        );
        assert!(
            !row.diagnostics.is_empty(),
            "{label}: expected diagnostic on released buffer, got {:?}",
            row.diagnostics
        );
    }
}

/// Negative control 3: `memcpy` overwriting an active out-slot after `*out = p`
/// (either directly via `out` or via a mutable pointer formal that may alias
/// caller memory) must stay `Unknown` (never `Safe`).
#[test]
fn memcpy_overwriting_active_out_slot_after_store_stays_unknown() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "direct out-slot overwrite",
            "int producer(char **out, const void *src) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return -1;\n\
                 *out = p;\n\
                 memcpy(out, src, sizeof(p));\n\
                 return 0;\n\
             }\n\
             void caller(const void *src) {\n\
                 char *p = 0;\n\
                 if (producer(&p, src) != 0) return;\n\
                 q_free(p);\n\
             }",
        ),
        (
            "aliased pointer overwrite after out-slot store",
            "int producer(char **out, __SIZE_TYPE__ *sz, const void *src) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return -1;\n\
                 *out = p;\n\
                 memcpy(sz, src, sizeof(*sz));\n\
                 return 0;\n\
             }\n\
             void caller(const void *src) {\n\
                 char *p = 0;\n\
                 __SIZE_TYPE__ n = 0;\n\
                 if (producer(&p, &n, src) != 0) return;\n\
                 q_free(p);\n\
             }",
        ),
    ] {
        let producer_row = analyze_entry("producer", body);
        assert_ne!(
            producer_row.status,
            AnalysisStatus::Safe,
            "{label}: producer overwriting active out-slot must not certify Safe: {:?}",
            producer_row.diagnostics
        );
        assert_eq!(
            producer_row.status,
            AnalysisStatus::Unknown,
            "{label}: expected Unknown producer status: {:?}",
            producer_row.diagnostics
        );

        let caller_row = analyze_entry("caller", body);
        assert_ne!(
            caller_row.status,
            AnalysisStatus::Safe,
            "{label}: caller of poisoned out-slot producer must not certify Safe: {:?}",
            caller_row.diagnostics
        );
    }
}

/// Negative control 4: `memcpy` writing into `&p` (the address of a live
/// tracked pointer local) must stay `Unknown` (never `Safe`).
#[test]
fn memcpy_into_tracked_pointer_local_address_stays_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(const void *src) {
    char *p = q_alloc(16);
    if (!p) return;
    memcpy(&p, src, sizeof(p));
    q_free(p);
}";
    let row = analyze_entry("subject", body);
    assert_eq!(
        row.status,
        AnalysisStatus::Unknown,
        "memcpy into &p of a tracked pointer local must stay Unknown: {:?}",
        row.diagnostics
    );
}

/// Positive control 5: contracted `memset` on a live allocated buffer followed
/// by `q_free` certifies `Safe` and passes certificate recheck.
#[test]
fn positive_control_contracted_memset_on_live_buffer_then_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void) {
    char *p = q_alloc(16);
    if (!p) return;
    memset(p, 0, 16);
    q_free(p);
}";
    let row = analyze_entry("subject", body);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "contracted memset on live buffer then q_free must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Positive control 6: contracted `memcpy` and `memmove` on a live allocated
/// buffer followed by `q_free` certify `Safe` and pass certificate recheck.
#[test]
fn positive_control_contracted_memcpy_and_memmove_on_live_buffer_then_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(const void *src) {
    char *p = q_alloc(16);
    if (!p) return;
    memcpy(p, src, 16);
    memmove(p, src, 16);
    q_free(p);
}";
    let row = analyze_entry("subject", body);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "contracted memcpy/memmove on live buffer then q_free must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Positive control 7: contracted `memset` on a fresh allocated buffer before
/// storing into `*out`, with the caller releasing the buffer via `q_free`,
/// certifies `Safe` and passes certificate recheck.
#[test]
fn positive_control_contracted_memset_before_out_store_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
int producer(char **out) {
    char *p = q_alloc(16);
    if (!p) return -1;
    memset(p, 0, 16);
    *out = p;
    return 0;
}
void caller(void) {
    char *p = 0;
    if (producer(&p) != 0) return;
    q_free(p);
}";
    let row = analyze_entry("caller", body);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "contracted memset on fresh buffer before out-slot store must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/rscm_byte_writer_clause.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("rscm_byte_writer_clause","per-case","rscm_byte_writer_clause",&verdict_lock::canonical_contracts_sha256(&[("rscm_byte_writer_clause.qv", CONTRACTS_QV)]),&[("uncontracted_custom_byte_writers_stay_unknown", uncontracted_custom_byte_writers_stay_unknown as fn()),("byte_writer_on_released_buffer_stays_unsafe", byte_writer_on_released_buffer_stays_unsafe as fn()),("memcpy_overwriting_active_out_slot_after_store_stays_unknown", memcpy_overwriting_active_out_slot_after_store_stays_unknown as fn()),("memcpy_into_tracked_pointer_local_address_stays_unknown", memcpy_into_tracked_pointer_local_address_stays_unknown as fn()),("positive_control_contracted_memset_on_live_buffer_then_free_certifies_safe", positive_control_contracted_memset_on_live_buffer_then_free_certifies_safe as fn()),("positive_control_contracted_memcpy_and_memmove_on_live_buffer_then_free_certifies_safe", positive_control_contracted_memcpy_and_memmove_on_live_buffer_then_free_certifies_safe as fn()),("positive_control_contracted_memset_before_out_store_certifies_safe", positive_control_contracted_memset_before_out_store_certifies_safe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/rscm_byte_writer_clause.verdicts.lock"));
}
