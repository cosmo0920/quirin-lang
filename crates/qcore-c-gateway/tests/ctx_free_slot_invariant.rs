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

//! Card `CTX-C6-FREE-SLOT-INVARIANT`:
//! fail-closed conformance controls for the cross-field free-slot invariant
//! (`fd == -1 -> ssl == NULL`) and caller premise `P-FD-NONNEG`.
//!
//! Negative fail-closed controls:
//! 1. Closing `s->fd` on an untracked formal `struct slot *s` without freeing
//!    `s->ssl`, or closing a local `fd` without freeing a local `ssl`, stays
//!    non-`Safe` (never `Safe`).
//! 2. Overwriting `s->ssl` guarded only by `s->fd == -1` without checking
//!    `s->ssl == NULL` or freeing old `s->ssl` stays non-`Safe` (never `Safe`),
//!    both on a formal `struct slot *s` and on a freshly allocated local slot.
//! 3. Overwriting a local `ssl` guarded only by `fd == -1` or `fd < 0` without
//!    freeing the previous `ssl` (including when a caller violates
//!    `P-FD-NONNEG` by supplying `fd = -1` alongside a live `ssl`) diagnoses a
//!    leak (`Unsafe`, never `Safe`).
//! 4. Returning early on a single-field check (`fd < 0` while `ssl` is live, or
//!    `!ssl` while `fd` is open) diagnoses a leak (`Unsafe`, never `Safe`).
//!
//! Positive controls:
//! 5. Independent explicit single-field guards (`if (fd >= 0) k_close(fd);`
//!    and `if (ssl) q_free(ssl);`) certify `AnalysisStatus::Safe` and pass
//!    `check_legacy_safety_certificate`.
//! 6. Explicit free-before-overwrite on `ssl` (`if (ssl) q_free(ssl);`)
//!    paired with independent explicit guards on `fd` and `ssl` certifies
//!    `AnalysisStatus::Safe` and passes `check_legacy_safety_certificate`.
//!
//! Lean parity: `QCore.CtxFreeSlotInvariant`
//! (`proof/AuditCtxFreeSlotInvariant.lean`).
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

const SLOT_CONTRACTS_QV: &str = "\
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

extern fn k_open(path: ptr<const, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(path);
    ensures normal resource_return_owned(sentinel);
    ensures normal resource_return_kind(descriptor);
};

extern fn k_close(fd: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_released(fd, valid);
    ensures normal resource_kind(fd, descriptor);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: `__SIZE_TYPE__` for `size_t`, no plain
// `long`/`unsigned long` at contract positions, no `typedef enum`, no `#include`.
const HEADERS: &str = "\
struct slot {
    int fd;
    void *ssl;
};
extern void *q_alloc(__SIZE_TYPE__ n);
extern void q_free(void *p);
extern int k_open(const char *path);
extern int k_close(int fd);
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CTX-C6-FREE-SLOT-INVARIANT test: {reason}");
            false
        }
    }
}

fn slot_contracts() -> ResourceContracts {
    let sources = BTreeMap::from([(
        "test/slot_resources.qv".to_owned(),
        SLOT_CONTRACTS_QV.to_owned(),
    )]);
    load_resource_contract_sources(&sources).expect("test .qv contract module loads")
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

/// Negative fail-closed control 1: closing `s->fd` on a formal `struct slot *s`
/// without freeing `s->ssl`, or closing a local `fd` without freeing a live
/// `ssl`, stays non-`Safe`.
#[test]
fn closing_fd_without_freeing_ssl_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = slot_contracts();

    for source in [
        "void subject(struct slot *s) { if (!s) return; \
         if (s->fd >= 0) { k_close(s->fd); s->fd = -1; } }",
        "void subject(const char *path) { \
         struct slot *s = (struct slot *)q_alloc(sizeof(*s)); \
         if (!s) return; \
         int fd = k_open(path); \
         s->ssl = q_alloc(8); \
         if (fd >= 0) { k_close(fd); } \
         q_free(s); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }

    let local_source = "void subject(const char *path) { \
                        int fd = k_open(path); \
                        void *ssl = q_alloc(8); \
                        if (fd >= 0) { k_close(fd); } }";
    let local_run = run_subject(local_source, &contracts);
    assert_eq!(
        local_run.status,
        AnalysisStatus::Unsafe,
        "{local_source}: {local_run:?}"
    );
    assert!(local_run.has_leak(), "{local_source}: {local_run:?}");
}

/// Negative fail-closed control 2: overwriting `s->ssl` guarded only by
/// `s->fd == -1` without checking `s->ssl == NULL` or freeing old `s->ssl`
/// stays non-`Safe` (never `Safe`).
#[test]
fn overwrite_struct_ssl_under_fd_guard_without_ssl_check_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let contracts = slot_contracts();

    for source in [
        "void subject(struct slot *s) { if (!s) return; \
         s->ssl = q_alloc(8); \
         if (s->fd == -1) { s->ssl = q_alloc(8); } }",
        "void subject(struct slot *s) { if (!s) return; \
         s->ssl = q_alloc(8); \
         void *p = q_alloc(8); if (!p) return; \
         if (s->fd == -1) { s->ssl = p; } else { q_free(p); } }",
        "void subject(void) { \
         struct slot *s = (struct slot *)q_alloc(sizeof(*s)); \
         if (!s) return; \
         s->fd = -1; \
         s->ssl = q_alloc(8); \
         if (s->fd == -1) { s->ssl = q_alloc(8); } \
         q_free(s); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_ne!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Negative fail-closed control 3: overwriting a local `ssl` guarded only by
/// `fd < 0` or `fd == -1` (including a caller violating `P-FD-NONNEG` by
/// supplying `fd = -1` alongside a live `ssl`) without freeing the previous
/// `ssl` diagnoses a leak (`Unsafe`, never `Safe`).
#[test]
fn overwrite_local_ssl_under_fd_guard_without_free_stays_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let contracts = slot_contracts();

    for source in [
        "void subject(const char *path) { \
         int fd = k_open(path); \
         void *ssl = q_alloc(8); \
         if (fd < 0) { \
             ssl = q_alloc(8); \
             if (ssl) { q_free(ssl); } \
             return; \
         } \
         k_close(fd); \
         if (ssl) { q_free(ssl); } }",
        "void subject(void) { \
         int fd = -1; \
         void *ssl = q_alloc(8); \
         if (fd == -1) { \
             ssl = q_alloc(8); \
             if (ssl) { q_free(ssl); } \
             return; \
         } \
         if (ssl) { q_free(ssl); } }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
        assert!(run.has_leak(), "{source}: {run:?}");
    }
}

/// Negative fail-closed control 4: returning early on a single-field check
/// (`fd < 0` while `ssl` is live, or `!ssl` while `fd` is open) diagnoses a
/// leak (`Unsafe`, never `Safe`).
#[test]
fn single_field_early_return_without_releasing_other_field_stays_unsafe_leak() {
    if !clang_available() {
        return;
    }
    let contracts = slot_contracts();

    for source in [
        "void subject(const char *path) { \
         int fd = k_open(path); \
         void *ssl = q_alloc(8); \
         if (fd < 0) { return; } \
         k_close(fd); \
         if (ssl) { q_free(ssl); } }",
        "void subject(const char *path) { \
         int fd = k_open(path); \
         void *ssl = q_alloc(8); \
         if (!ssl) { return; } \
         if (fd >= 0) { k_close(fd); } \
         q_free(ssl); }",
    ] {
        let run = run_subject(source, &contracts);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
        assert!(run.has_leak(), "{source}: {run:?}");
    }
}

/// Positive control 1: independent explicit single-field guards
/// (`if (fd >= 0) k_close(fd);` and `if (ssl) q_free(ssl);`) certify
/// `AnalysisStatus::Safe` and pass `check_legacy_safety_certificate`.
#[test]
fn independent_explicit_fd_and_ssl_guards_certify_safe() {
    if !clang_available() {
        return;
    }
    let contracts = slot_contracts();
    let source = "void subject(const char *path) { \
                  int fd = k_open(path); \
                  void *ssl = q_alloc(8); \
                  if (fd >= 0) { k_close(fd); } \
                  if (ssl) { q_free(ssl); } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Positive control 2: explicit free-before-overwrite on `ssl`
/// (`if (ssl) q_free(ssl);`) paired with explicit single-field guards on `fd`
/// and `ssl` certifies `AnalysisStatus::Safe` and passes
/// `check_legacy_safety_certificate`.
#[test]
fn explicit_free_before_overwrite_and_guards_certify_safe() {
    if !clang_available() {
        return;
    }
    let contracts = slot_contracts();
    let source = "void subject(const char *path) { \
                  int fd = k_open(path); \
                  void *ssl = q_alloc(8); \
                  if (fd < 0) { \
                      if (ssl) { q_free(ssl); } \
                      ssl = q_alloc(8); \
                      if (ssl) { q_free(ssl); } \
                      return; \
                  } \
                  k_close(fd); \
                  if (ssl) { q_free(ssl); } }";
    let run = run_subject(source, &contracts);
    assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
}

/// Every case above, replayed and pinned by
/// `locks/ctx_free_slot_invariant.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "ctx_free_slot_invariant",
        "subject",
        "ctx_free_slot_invariant",
        &verdict_lock::canonical_contracts_sha256(&[("test/slot_resources.qv", SLOT_CONTRACTS_QV)]),
        &[
            (
                "closing_fd_without_freeing_ssl_stays_non_safe",
                closing_fd_without_freeing_ssl_stays_non_safe as fn(),
            ),
            (
                "overwrite_struct_ssl_under_fd_guard_without_ssl_check_stays_non_safe",
                overwrite_struct_ssl_under_fd_guard_without_ssl_check_stays_non_safe as fn(),
            ),
            (
                "overwrite_local_ssl_under_fd_guard_without_free_stays_unsafe_leak",
                overwrite_local_ssl_under_fd_guard_without_free_stays_unsafe_leak as fn(),
            ),
            (
                "single_field_early_return_without_releasing_other_field_stays_unsafe_leak",
                single_field_early_return_without_releasing_other_field_stays_unsafe_leak as fn(),
            ),
            (
                "independent_explicit_fd_and_ssl_guards_certify_safe",
                independent_explicit_fd_and_ssl_guards_certify_safe as fn(),
            ),
            (
                "explicit_free_before_overwrite_and_guards_certify_safe",
                explicit_free_before_overwrite_and_guards_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/ctx_free_slot_invariant.verdicts.lock"));
}
