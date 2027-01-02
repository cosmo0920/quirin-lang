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

//! Card W47-ALIAS-NONNULL-ALLOCATOR-RESULTS:
//! a contracted allocator returning a **nullable** owned pointer
//! (`resource_return_owned(nullable)`) dereferenced without a NULL test
//! (`struct S *s = q_nullable_alloc(); s->a = 1; q_nullable_free(s);`) must
//! stay non-`Safe` (fail-closed / `Unknown` or `Unsafe`), whereas a contracted
//! allocator returning a **nonnull** owned pointer
//! (`resource_return_owned(nonnull)`) or a NULL-checked nullable allocator
//! (`if (!s) return; s->a = 1; q_free(s);`) certifies `Safe`.
//!
//! - Negative fail-closed controls:
//!   1. Dereferencing a nullable allocator result without a NULL check
//!      (member store `s->a = 1`, member read `int v = s->a`, aliased local
//!      `struct S *t = s; t->a = 1;`, with either `q_nullable_free(s)` or
//!      `q_free(s)`) stays non-`Safe` (`Unknown`).
//!   2. Passing an unchecked nullable allocator result to a `nonnull`
//!      releasing callee (`q_free(s)`) stays non-`Safe` (`Unknown`).
//!   3. Leaking an unchecked nullable allocator result (or leaking on the
//!      non-null arm after a NULL check) stays non-`Safe` (`Unsafe` / `Leak`).
//! - Positive controls:
//!   4. NULL-checked nullable allocator (`if (!s) return; s->a = 1; q_free(s);`
//!   and guarded branches) certifies `Safe` with certificate recheck.
//!   5. Nonnull allocator (`struct S *s = q_alloc(); s->a = 1; q_free(s);`)
//!   certifies `Safe` with certificate recheck.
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
struct S {
    int a;
    int b;
};
void *q_nullable_alloc(void);
void *q_alloc(void);
void q_free(void *p);
void q_nullable_free(void *p);
";

const CONTRACTS_TEXT: &str = "\
module contract;

extern fn q_nullable_alloc() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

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

extern fn q_nullable_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    let files = BTreeMap::from([(
        "alias_nonnull_allocator_results.qcore".to_owned(),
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
    diagnostics: Vec<LegacyDiagnosticKind>,
}

impl Run {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }

    fn unknown(&self) -> bool {
        self.status == AnalysisStatus::Unknown
    }

    fn unsafe_(&self) -> bool {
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
// 1. Unchecked dereference of a nullable allocator result stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn unchecked_deref_of_nullable_allocator_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct S *s = q_nullable_alloc(); s->a = 1; q_nullable_free(s); }",
        "void subject(void) { struct S *s = q_nullable_alloc(); s->a = 1; q_free(s); }",
        "int subject(void) { struct S *s = q_nullable_alloc(); int v = s->a; q_nullable_free(s); return v; }",
        "void subject(void) { struct S *s = q_nullable_alloc(); struct S *t = s; t->a = 1; q_nullable_free(s); }",
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.unknown(),
            "unchecked deref of nullable allocator result must stay Unknown (non-Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 2. Passing unchecked nullable allocator result to nonnull free stays non-Safe
// ---------------------------------------------------------------------------

#[test]
fn unchecked_nullable_allocator_to_nonnull_release_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct S *s = q_nullable_alloc(); q_free(s); }",
        "void subject(void) { struct S *s = q_nullable_alloc(); struct S *t = s; q_free(t); }",
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.unknown(),
            "unchecked nullable allocator result passed to nonnull release must stay Unknown (non-Safe): {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 3. Leaking an unchecked nullable allocator result stays non-Safe (Unsafe)
// ---------------------------------------------------------------------------

#[test]
fn leaked_nullable_allocator_result_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct S *s = q_nullable_alloc(); (void)s; }",
        "void subject(void) { struct S *s = q_nullable_alloc(); if (!s) return; s->a = 1; }",
    ] {
        let res = run(source);
        assert!(
            !res.safe() && res.unsafe_(),
            "leaked nullable allocator result must stay Unsafe (non-Safe): {source}\n{res:?}"
        );
        assert!(
            res.diagnostics
                .iter()
                .any(|d| matches!(d, LegacyDiagnosticKind::Leak { .. })),
            "leaked nullable allocator result must report Leak: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 4. Positive control: NULL-checked nullable allocator certifies Safe
// ---------------------------------------------------------------------------

#[test]
fn null_checked_nullable_allocator_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(void) { struct S *s = q_nullable_alloc(); if (!s) return; s->a = 1; q_free(s); }",
        "int subject(void) { struct S *s = q_nullable_alloc(); if (!s) return 0; s->a = 7; int v = s->a; q_free(s); return v; }",
        "void subject(void) { struct S *s = q_nullable_alloc(); if (s) { s->a = 1; q_free(s); } }",
        "void subject(void) { struct S *s = q_nullable_alloc(); if (s) { s->a = 1; } q_nullable_free(s); }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "NULL-checked nullable allocator must certify Safe: {source}\n{res:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// 5. Positive control: nonnull allocator certifies Safe without NULL check
// ---------------------------------------------------------------------------

#[test]
fn nonnull_allocator_certifies_safe() {
    if !clang_available() {
        return;
    }
    // `run` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(void) { struct S *s = q_alloc(); s->a = 1; q_free(s); }",
        "int subject(void) { struct S *s = q_alloc(); s->a = 42; int v = s->a; q_free(s); return v; }",
        "void subject(void) { struct S *s = q_alloc(); s->a = 1; q_nullable_free(s); }",
    ] {
        let res = run(source);
        assert!(
            res.safe(),
            "nonnull allocator must certify Safe: {source}\n{res:?}"
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/alias_nonnull_allocator_results.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "alias_nonnull_allocator_results",
        "subject",
        "alias_nonnull_allocator_results",
        &verdict_lock::canonical_contracts_sha256(&[(
            "alias_nonnull_allocator_results.qcore",
            CONTRACTS_TEXT,
        )]),
        &[
            (
                "unchecked_deref_of_nullable_allocator_stays_non_safe",
                unchecked_deref_of_nullable_allocator_stays_non_safe as fn(),
            ),
            (
                "unchecked_nullable_allocator_to_nonnull_release_stays_non_safe",
                unchecked_nullable_allocator_to_nonnull_release_stays_non_safe as fn(),
            ),
            (
                "leaked_nullable_allocator_result_stays_non_safe",
                leaked_nullable_allocator_result_stays_non_safe as fn(),
            ),
            (
                "null_checked_nullable_allocator_certifies_safe",
                null_checked_nullable_allocator_certifies_safe as fn(),
            ),
            (
                "nonnull_allocator_certifies_safe",
                nonnull_allocator_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/alias_nonnull_allocator_results.verdicts.lock"
    ));
}
