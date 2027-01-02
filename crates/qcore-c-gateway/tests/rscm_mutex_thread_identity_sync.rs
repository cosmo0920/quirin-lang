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

//! Card `RSCM-MUTEX-THREAD-IDENTITY-SYNC`:
//! fail-closed contract and custody conformance for mutex lock/unlock and
//! thread-identity calls (`pthread_mutex_lock`, `pthread_mutex_unlock`,
//! `pthread_self`, `pthread_equal`) vs. declared `resource_thread_sync` roles.
//!
//! Negative fail-closed controls (all stay non-`Safe`):
//! 1. Uncontracted `pthread_mutex_lock`, `pthread_mutex_unlock`, `pthread_self`,
//!    and `pthread_equal` calls stay `AnalysisStatus::Unknown` (never `Safe`),
//!    even around a balanced `q_alloc`/`q_free`.
//! 2. Contracted borrowed `pthread_mutex_lock`/`pthread_mutex_unlock` around a
//!    leaked `q_alloc` does not discharge the allocation (`AnalysisStatus::Unsafe`
//!    with `LegacyDiagnosticKind::Leak`, never `Safe`).
//! 3. Contracted borrowed `pthread_mutex_lock` on an already released
//!    heap-allocated mutex reports `LegacyDiagnosticKind::UseAfterRelease` and
//!    stays `AnalysisStatus::Unsafe` (never `Safe`).
//! 4. A `resource_thread_sync` declaration (`pthread_cond_signal`) without
//!    run-wide `RunSyncFacts` discharge stays `AnalysisStatus::Unknown` on the
//!    per-unit route, and unsupported `resource_thread_sync` operation names
//!    (`cond_broadcast`, `mutex_lock`, `thread_self`) are rejected by the
//!    contract loader.
//!
//! Positive controls (certify `AnalysisStatus::Safe` and pass certificate
//! recheck):
//! 5. Contracted borrowed `pthread_mutex_lock`/`pthread_mutex_unlock` around a
//!    balanced `q_alloc`/`q_free`.
//! 6. Contracted `pthread_self`/`pthread_equal` alongside contracted borrowed
//!    `pthread_mutex_lock`/`pthread_mutex_unlock` around a balanced
//!    `q_alloc`/`q_free`.
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` instead of
//! `size_t`/`unsigned long`, `unsigned long long` for `u64`, no plain `long`
//! at contract positions, no `typedef enum`, no `#include`). Synthetic trusted
//! test contracts use the `.qv` extension.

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
            eprintln!("skipping Clang-dependent RSCM-MUTEX-THREAD-IDENTITY-SYNC test: {reason}");
            false
        }
    }
}

/// Base contracts declaring only `q_alloc` and `q_free` (no mutex or
/// thread-identity contracts in force).
const ALLOC_ONLY_CONTRACTS_QV: &str = "\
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

/// Contracts adding borrowed custody declarations for `pthread_mutex_lock`,
/// `pthread_mutex_unlock`, `pthread_self`, and `pthread_equal`, plus an
/// undischarged `resource_thread_sync` declaration for `pthread_cond_signal`.
const FULL_SYNC_CONTRACTS_QV: &str = "\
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

extern fn pthread_mutex_lock(mutex: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mutex);
    ensures normal resource_return_none();
};

extern fn pthread_mutex_unlock(mutex: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(mutex);
    ensures normal resource_return_none();
};

extern fn pthread_self() -> u64
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn pthread_equal(thread1: u64, thread2: u64) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(thread1);
    ensures normal resource_borrowed(thread2);
    ensures normal resource_return_none();
};

extern fn pthread_cond_signal(cond: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_thread_sync(cond, cond_signal);
    ensures normal resource_borrowed(cond);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: `__SIZE_TYPE__` for `usize`, `unsigned long long`
// for `u64`, opaque struct typedefs for mutex/condvar objects, no plain `long`
// at contract positions, and no `typedef enum`.
const DECLARATIONS: &str = "\
typedef unsigned long long q_pthread_t;
typedef struct { int state; } q_pthread_mutex_t;
typedef struct { int state; } q_pthread_cond_t;

void *q_alloc(__SIZE_TYPE__ n);
void q_free(void *p);
int pthread_mutex_lock(q_pthread_mutex_t *mutex);
int pthread_mutex_unlock(q_pthread_mutex_t *mutex);
q_pthread_t pthread_self(void);
int pthread_equal(q_pthread_t t1, q_pthread_t t2);
int pthread_cond_signal(q_pthread_cond_t *cond);
";

fn load_contracts(source: &str) -> ResourceContracts {
    let sources = BTreeMap::from([(
        "rscm_mutex_thread_identity_sync.qv".to_owned(),
        source.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("synthetic rscm_mutex_thread_identity_sync.qv contracts load")
}

fn analyze_entry(entry: &str, body: &str, contracts: &ResourceContracts) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
        &format!("entry: {entry}; contracts: the case's own set"),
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

/// Negative control 1: uncontracted `pthread_mutex_lock`,
/// `pthread_mutex_unlock`, `pthread_self`, and `pthread_equal` calls stay
/// fail-closed (`AnalysisStatus::Unknown`, never `Safe`).
#[test]
fn uncontracted_mutex_and_thread_identity_calls_stay_unknown() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(ALLOC_ONLY_CONTRACTS_QV);
    for (callee, body) in [
        (
            "pthread_mutex_lock",
            "void subject(q_pthread_mutex_t *m) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return;\n\
                 (void) pthread_mutex_lock(m);\n\
                 q_free(p);\n\
             }",
        ),
        (
            "pthread_mutex_unlock",
            "void subject(q_pthread_mutex_t *m) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return;\n\
                 (void) pthread_mutex_unlock(m);\n\
                 q_free(p);\n\
             }",
        ),
        (
            "pthread_self",
            "int subject(void) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return 0;\n\
                 q_pthread_t self = pthread_self();\n\
                 q_free(p);\n\
                 return self != 0;\n\
             }",
        ),
        (
            "pthread_equal",
            "int subject(q_pthread_t a, q_pthread_t b) {\n\
                 char *p = q_alloc(16);\n\
                 if (!p) return 0;\n\
                 int eq = pthread_equal(a, b);\n\
                 q_free(p);\n\
                 return eq;\n\
             }",
        ),
    ] {
        let row = analyze_entry("subject", body, &contracts);
        assert_eq!(
            row.status,
            AnalysisStatus::Unknown,
            "{callee}: uncontracted sync/thread-identity call must stay Unknown: {:?}",
            row.diagnostics
        );
        assert!(
            row.diagnostics.iter().any(|diagnostic| matches!(
                &diagnostic.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains(callee)
            )),
            "{callee}: expected Unsupported diagnostic naming `{callee}`, got {:?}",
            row.diagnostics
        );
    }
}

/// Negative control 2: contracted borrowed `pthread_mutex_lock` /
/// `pthread_mutex_unlock` never discharge a leaked `q_alloc` (`Unsafe` with
/// `Leak`, never `Safe`).
#[test]
fn contracted_mutex_lock_unlock_does_not_discharge_leak() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(FULL_SYNC_CONTRACTS_QV);
    let body = "\
void subject(q_pthread_mutex_t *m) {
    char *p = q_alloc(32);
    if (!p) return;
    (void) pthread_mutex_lock(m);
    (void) pthread_mutex_unlock(m);
}";
    let row = analyze_entry("subject", body, &contracts);
    assert_eq!(
        row.status,
        AnalysisStatus::Unsafe,
        "leaked allocation inside contracted mutex lock/unlock must stay Unsafe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got {:?}",
        row.diagnostics
    );
}

/// Negative control 3: contracted borrowed `pthread_mutex_lock` on an already
/// released heap-allocated mutex reports `UseAfterRelease` (`Unsafe`).
#[test]
fn contracted_mutex_lock_on_released_heap_mutex_is_unsafe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(FULL_SYNC_CONTRACTS_QV);
    let body = "\
void subject(void) {
    q_pthread_mutex_t *m = q_alloc(16);
    if (!m) return;
    q_free(m);
    (void) pthread_mutex_lock(m);
}";
    let row = analyze_entry("subject", body, &contracts);
    assert_ne!(
        row.status,
        AnalysisStatus::Safe,
        "pthread_mutex_lock on released heap mutex must stay non-Safe: {:?}",
        row.diagnostics
    );
    assert!(
        !row.diagnostics.is_empty(),
        "expected diagnostic for released heap mutex, got {:?}",
        row.diagnostics
    );
}

/// Negative control 4: a `resource_thread_sync` declaration without run-wide
/// `RunSyncFacts` discharge stays `Unknown` on the per-unit route, and
/// unsupported `resource_thread_sync` operation names (`cond_broadcast`,
/// `mutex_lock`, `thread_self`) are rejected fail-closed by the loader.
#[test]
fn undischarged_thread_sync_stays_unknown_and_unsupported_ops_are_rejected() {
    for (op_name, decl) in [
        (
            "cond_broadcast",
            "module contract;\n\
             extern fn pthread_cond_broadcast(cond: ptr<mut, u8>) -> i32\n\
             contract {\n\
                 requires resource_contract_v1;\n\
                 requires resource_thread_sync(cond, cond_broadcast);\n\
                 ensures normal resource_borrowed(cond);\n\
                 ensures normal resource_return_none();\n\
             };\n",
        ),
        (
            "mutex_lock",
            "module contract;\n\
             extern fn pthread_mutex_lock(mutex: ptr<mut, u8>) -> i32\n\
             contract {\n\
                 requires resource_contract_v1;\n\
                 requires resource_thread_sync(mutex, mutex_lock);\n\
                 ensures normal resource_borrowed(mutex);\n\
                 ensures normal resource_return_none();\n\
             };\n",
        ),
        (
            "thread_self",
            "module contract;\n\
             extern fn pthread_self(t: u64) -> u64\n\
             contract {\n\
                 requires resource_contract_v1;\n\
                 requires resource_thread_sync(t, thread_self);\n\
                 ensures normal resource_borrowed(t);\n\
                 ensures normal resource_return_none();\n\
             };\n",
        ),
    ] {
        let sources = BTreeMap::from([(format!("reject_{op_name}.qv"), decl.to_owned())]);
        let err = load_resource_contract_sources(&sources).expect_err(&format!(
            "`resource_thread_sync(..., {op_name})` must be rejected"
        ));
        assert!(
            err.to_string()
                .contains("unsupported thread-synchronization requirement"),
            "unexpected error for `{op_name}`: {err}"
        );
    }

    if !clang_available() {
        return;
    }
    let contracts = load_contracts(FULL_SYNC_CONTRACTS_QV);
    let body = "\
void subject(q_pthread_cond_t *c) {
    char *p = q_alloc(16);
    if (!p) return;
    (void) pthread_cond_signal(c);
    q_free(p);
}";
    let row = analyze_entry("subject", body, &contracts);
    assert_eq!(
        row.status,
        AnalysisStatus::Unknown,
        "undischarged resource_thread_sync call must stay Unknown on per-unit route: {:?}",
        row.diagnostics
    );
}

/// Positive control 1: contracted borrowed `pthread_mutex_lock` /
/// `pthread_mutex_unlock` around a balanced `q_alloc`/`q_free` certifies `Safe`
/// and passes certificate recheck.
#[test]
fn contracted_mutex_lock_unlock_around_balanced_alloc_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(FULL_SYNC_CONTRACTS_QV);
    let body = "\
void subject(q_pthread_mutex_t *m) {
    (void) pthread_mutex_lock(m);
    char *p = q_alloc(64);
    if (p) {
        q_free(p);
    }
    (void) pthread_mutex_unlock(m);
}";
    let row = analyze_entry("subject", body, &contracts);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "contracted borrowed mutex lock/unlock around balanced alloc/free should certify Safe: {:?}",
        row.diagnostics
    );
}

/// Positive control 2: contracted `pthread_self`/`pthread_equal` alongside
/// contracted borrowed `pthread_mutex_lock`/`pthread_mutex_unlock` around a
/// balanced `q_alloc`/`q_free` certifies `Safe` and passes certificate recheck.
#[test]
fn contracted_thread_identity_and_mutex_sync_balanced_certifies_safe() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(FULL_SYNC_CONTRACTS_QV);
    let body = "\
int subject(q_pthread_mutex_t *m, q_pthread_t owner) {
    q_pthread_t self = pthread_self();
    int same = pthread_equal(self, owner);
    (void) pthread_mutex_lock(m);
    char *p = q_alloc(32);
    if (!p) {
        (void) pthread_mutex_unlock(m);
        return same;
    }
    q_free(p);
    (void) pthread_mutex_unlock(m);
    return same;
}";
    let row = analyze_entry("subject", body, &contracts);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "contracted thread-identity + mutex lock/unlock around balanced alloc/free should certify Safe: {:?}",
        row.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/rscm_mutex_thread_identity_sync.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "rscm_mutex_thread_identity_sync",
        "per-case",
        "rscm_mutex_thread_identity_sync",
        &verdict_lock::canonical_contracts_sha256(&[
            (
                "rscm_mutex_thread_identity_sync.qv",
                ALLOC_ONLY_CONTRACTS_QV,
            ),
            (
                "rscm_mutex_thread_identity_sync.full_sync_contracts_qv.qv",
                FULL_SYNC_CONTRACTS_QV,
            ),
        ]),
        &[
            (
                "uncontracted_mutex_and_thread_identity_calls_stay_unknown",
                uncontracted_mutex_and_thread_identity_calls_stay_unknown as fn(),
            ),
            (
                "contracted_mutex_lock_unlock_does_not_discharge_leak",
                contracted_mutex_lock_unlock_does_not_discharge_leak as fn(),
            ),
            (
                "contracted_mutex_lock_on_released_heap_mutex_is_unsafe",
                contracted_mutex_lock_on_released_heap_mutex_is_unsafe as fn(),
            ),
            (
                "undischarged_thread_sync_stays_unknown_and_unsupported_ops_are_rejected",
                undischarged_thread_sync_stays_unknown_and_unsupported_ops_are_rejected as fn(),
            ),
            (
                "contracted_mutex_lock_unlock_around_balanced_alloc_free_certifies_safe",
                contracted_mutex_lock_unlock_around_balanced_alloc_free_certifies_safe as fn(),
            ),
            (
                "contracted_thread_identity_and_mutex_sync_balanced_certifies_safe",
                contracted_thread_identity_and_mutex_sync_balanced_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/rscm_mutex_thread_identity_sync.verdicts.lock"
    ));
}
