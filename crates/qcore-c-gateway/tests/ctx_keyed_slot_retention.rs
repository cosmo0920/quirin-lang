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

//! Card `CTX-C1-KEYED-SLOT-RETENTION`:
//! fail-closed conformance controls for keyed-slot retention via
//! `pthread_setspecific` / `pthread_getspecific` / `pthread_key_t`.
//!
//! Negative fail-closed controls:
//! 1. Storing `q_alloc(8)` via uncontracted `pthread_setspecific(key, p)`
//!    (for an external-linkage key, an internal-linkage `static` key, or a
//!    pointer-reached key `node->thread_key`) stays non-`Safe`, whether or not
//!    `p` is freed afterwards.
//! 2. Storing `q_alloc(8)` via a plain `resource_borrowed` `pthread_setspecific`
//!    without freeing `p` (including slot overwrite with a second allocation or
//!    an unchecked/failing setter return) diagnoses a leak (`Unsafe`, never
//!    `Safe`).
//! 3. Storing `q_alloc(8)` into an untracked key (external-linkage, internal-
//!    linkage `static`, or pointer-reached `node->thread_key`) under
//!    `libc/threads.qv`'s `resource_retained_by(pointer, global)` stays
//!    non-`Safe` (`retention-undecided` / `Leak`, never `Safe`).
//! 4. Creating a key with a non-NULL destructor (`pthread_key_create(&k, dtor)`)
//!    is withdrawn by `resource_literal_argument(destructor, 0)` and stays
//!    `Unknown` (never `Safe`).
//! 5. Freeing `q_alloc(8)` while a tracked automatic key still holds it stays
//!    non-`Safe` (`retention-released-while-held`, never `Safe`).
//! 6. Freeing `pthread_getspecific(key)` (whose contract is
//!    `resource_return_none()`) refuses fail-closed (`Unknown`, never `Safe`).
//!
//! Positive controls:
//! 7. Direct `q_alloc(8)` + `q_free(p)` certifies `AnalysisStatus::Safe` and
//!    passes `check_legacy_safety_certificate`.
//! 8. A tracked automatic `pthread_key_t k` created with a NULL destructor
//!    (`pthread_key_create(&k, 0)`), storing `q_alloc(8)`, deleting the key
//!    first (`pthread_key_delete(k)`), and then freeing `q_free(p)` certifies
//!    `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`.
//!
//! Lean parity: `QCore.CtxKeyedSlotRetention`
//! (`proof/AuditCtxKeyedSlotRetention.lean`).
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

const LIBC_THREADS_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/threads.qv");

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

const BORROWED_SETSPECIFIC_QV: &str = "\
module contract;

extern fn pthread_setspecific(key: u32, pointer: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(key);
    ensures normal resource_borrowed(pointer);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, `unsigned int` for
// `pthread_key_t`, no plain `long`/`unsigned long` at contract positions, no
// `typedef enum`, no `#include`.
const HEADERS: &str = "\
typedef unsigned int pthread_key_t;
struct key_holder {
    pthread_key_t thread_key;
};
extern void *q_alloc(__SIZE_TYPE__ n);
extern void q_free(void *p);
extern int pthread_key_create(pthread_key_t *key, void (*destructor)(void *));
extern int pthread_key_delete(pthread_key_t key);
extern int pthread_setspecific(pthread_key_t key, const void *pointer);
extern void *pthread_getspecific(pthread_key_t key);
extern pthread_key_t ext_key;
static pthread_key_t static_key;
extern void custom_dtor(void *p);
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CTX-C1-KEYED-SLOT-RETENTION test: {reason}");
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

impl Run {
    fn has_leak(&self) -> bool {
        self.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
    }

    fn has_unsupported(&self, fragment: &str) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(
                kind,
                LegacyDiagnosticKind::Unsupported { description } if description.contains(fragment)
            )
        })
    }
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

/// Negative fail-closed control 1: storing `q_alloc(8)` via uncontracted
/// `pthread_setspecific(key, p)` stays non-`Safe` for external, static, and
/// pointer-reached keys, both with and without a subsequent `q_free(p)`.
#[test]
fn uncontracted_setspecific_with_owned_alloc_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[("test/alloc.qv", ALLOC_CONTRACTS_QV)]);
    for source in [
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(ext_key, p); }",
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(ext_key, p); q_free(p); }",
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(static_key, p); }",
        "void subject(struct key_holder *node) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(node->thread_key, p); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Negative fail-closed control 2: storing `q_alloc(8)` via plain
/// `resource_borrowed` `pthread_setspecific(key, p)` without freeing `p`
/// (including overwrite with a second allocation or a failing setter return)
/// stays `Unsafe` with a leak diagnostic, never `Safe`.
#[test]
fn borrowed_setspecific_without_free_stays_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[
        ("test/alloc.qv", ALLOC_CONTRACTS_QV),
        ("test/borrowed_setspecific.qv", BORROWED_SETSPECIFIC_QV),
    ]);
    for source in [
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(static_key, p); }",
        "void subject(void) { void *p1 = q_alloc(8); if (!p1) return; \
         pthread_setspecific(static_key, p1); \
         void *p2 = q_alloc(8); if (!p2) return; \
         pthread_setspecific(static_key, p2); q_free(p2); }",
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         int rc = pthread_setspecific(ext_key, p); if (rc != 0) return; q_free(p); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
        assert!(run.has_leak(), "{source}: {run:?}");
    }
}

/// Negative fail-closed control 3: under `libc/threads.qv`'s
/// `resource_retained_by(pointer, global)`, storing `q_alloc(8)` into any
/// untracked key (external-linkage, internal-linkage `static`, or
/// pointer-reached `node->thread_key`) stays non-`Safe`, whether or not `p`
/// is freed afterwards.
#[test]
fn global_retention_untracked_keys_stay_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[
        ("test/alloc.qv", ALLOC_CONTRACTS_QV),
        ("libc/threads.qv", LIBC_THREADS_QV),
    ]);
    for source in [
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(ext_key, p); }",
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(ext_key, p); q_free(p); }",
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(static_key, p); }",
        "void subject(void) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(static_key, p); q_free(p); }",
        "void subject(struct key_holder *node) { void *p = q_alloc(8); if (!p) return; \
         pthread_setspecific(node->thread_key, p); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
        assert!(
            run.has_unsupported("retention-undecided")
                || run.has_unsupported("indirect memory access")
                || run.has_leak(),
            "{source}: {run:?}"
        );
    }
}

/// Negative fail-closed control 4: `pthread_key_create(&k, custom_dtor)` with
/// a non-NULL destructor is withdrawn by `resource_literal_argument(destructor, 0)`
/// and stays `Unknown` (never `Safe`).
#[test]
fn non_null_destructor_key_create_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[
        ("test/alloc.qv", ALLOC_CONTRACTS_QV),
        ("libc/threads.qv", LIBC_THREADS_QV),
    ]);
    let source = "void subject(void) { pthread_key_t k; \
                  int rc = pthread_key_create(&k, custom_dtor); \
                  if (rc == 0) { pthread_key_delete(k); } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
}

/// Negative fail-closed control 5: freeing `q_alloc(8)` while a tracked
/// automatic key still holds it refuses fail-closed (`retention-released-while-held`),
/// never `Safe`.
#[test]
fn freeing_owned_alloc_while_held_by_automatic_key_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[
        ("test/alloc.qv", ALLOC_CONTRACTS_QV),
        ("libc/threads.qv", LIBC_THREADS_QV),
    ]);
    let source = "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
                  if (rc == 0) { void *p = q_alloc(8); if (p) { \
                  pthread_setspecific(k, p); q_free(p); } pthread_key_delete(k); } }";
    let run = run_subject(source, &contracts);
    assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    assert!(
        run.has_unsupported("retention-released-while-held")
            || run.has_unsupported("retention-undecided"),
        "{source}: {run:?}"
    );
}

/// Negative fail-closed control 6: freeing the `resource_return_none()` result
/// of `pthread_getspecific(key)` refuses fail-closed (`Unknown`, never `Safe`).
#[test]
fn freeing_getspecific_result_stays_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[
        ("test/alloc.qv", ALLOC_CONTRACTS_QV),
        ("libc/threads.qv", LIBC_THREADS_QV),
    ]);
    let source = "void subject(void) { void *p = pthread_getspecific(static_key); \
                  if (p) { q_free(p); } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
}

/// Positive control 1: direct `q_alloc(8)` + `q_free(p)` certifies `Safe` and
/// its safety certificate rechecks.
#[test]
fn direct_q_alloc_and_q_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[
        ("test/alloc.qv", ALLOC_CONTRACTS_QV),
        ("libc/threads.qv", LIBC_THREADS_QV),
    ]);
    let source = "void subject(void) { void *p = q_alloc(8); if (p) { q_free(p); } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Positive control 2: a tracked automatic `pthread_key_t k` created with NULL
/// destructor, storing `q_alloc(8)`, deleting `k` first to end key retention,
/// and then freeing `p` certifies `Safe` and its safety certificate rechecks.
#[test]
fn automatic_key_delete_before_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(&[
        ("test/alloc.qv", ALLOC_CONTRACTS_QV),
        ("libc/threads.qv", LIBC_THREADS_QV),
    ]);
    let source = "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
                  if (rc == 0) { void *p = q_alloc(8); if (p) { \
                  pthread_setspecific(k, p); } pthread_key_delete(k); q_free(p); } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Every case above, replayed and pinned by
/// `locks/ctx_keyed_slot_retention.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ctx_keyed_slot_retention",
        "subject",
        "ctx_keyed_slot_retention",
        &verdict_lock::canonical_contracts_sha256(&[
            ("test/alloc.qv", ALLOC_CONTRACTS_QV),
            ("test/borrowed_setspecific.qv", BORROWED_SETSPECIFIC_QV),
            ("libc/threads.qv", LIBC_THREADS_QV),
        ]),
        &[
            (
                "uncontracted_setspecific_with_owned_alloc_stays_non_safe",
                uncontracted_setspecific_with_owned_alloc_stays_non_safe as fn(),
            ),
            (
                "borrowed_setspecific_without_free_stays_unsafe_leak",
                borrowed_setspecific_without_free_stays_unsafe_leak as fn(),
            ),
            (
                "global_retention_untracked_keys_stay_non_safe",
                global_retention_untracked_keys_stay_non_safe as fn(),
            ),
            (
                "non_null_destructor_key_create_stays_unknown",
                non_null_destructor_key_create_stays_unknown as fn(),
            ),
            (
                "freeing_owned_alloc_while_held_by_automatic_key_stays_non_safe",
                freeing_owned_alloc_while_held_by_automatic_key_stays_non_safe as fn(),
            ),
            (
                "freeing_getspecific_result_stays_unknown",
                freeing_getspecific_result_stays_unknown as fn(),
            ),
            (
                "direct_q_alloc_and_q_free_certifies_safe",
                direct_q_alloc_and_q_free_certifies_safe as fn(),
            ),
            (
                "automatic_key_delete_before_free_certifies_safe",
                automatic_key_delete_before_free_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ctx_keyed_slot_retention.verdicts.lock"));
}
