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

//! Card `RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS`:
//! fail-closed contract and custody conformance for `pthread_create` entry
//! arguments and rule 10j / rule 13u libc callback boundaries.
//!
//! Negative fail-closed controls (all stay non-`Safe`):
//! 1. Calling uncontracted `pthread_create(&tid, 0, worker_fn, p)` with an
//!    owned allocation `p` (both with and without a trailing `q_free(p)`)
//!    stays non-`Safe` and never silently discharges `p`.
//! 2. Passing an owned allocation `p` as `arg` to a synthetic `pthread_create`
//!    declared with `resource_borrowed(arg)` without freeing `p` stays
//!    non-`Safe` (never silently discharges `p`).
//! 3. Calling a synthetic `pthread_create` declared with rule 13u
//!    `resource_callback_invoked(start_routine, arg)` when `worker_fn` is
//!    unmodeled (extern/uncontracted), effectful (releases `arg`), or an open
//!    function pointer formal stays non-`Safe` (`Unknown` / `Unsafe`).
//!
//! Positive controls (certify `AnalysisStatus::Safe` and pass certificate
//! recheck):
//! 4. Direct single-threaded `q_alloc(8)` + `q_free(p)` without unmodeled
//!    thread spawn certifies `AnalysisStatus::Safe`.
//! 5. Direct single-threaded `q_alloc(8)` + contracted borrowed helper
//!    `inspect_buf(p)` + `q_free(p)` certifies `AnalysisStatus::Safe`.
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
            eprintln!(
                "skipping Clang-dependent RSCM-THREAD-SPAWN-AFTER-LIBC-CALLBACKS test: {reason}"
            );
            false
        }
    }
}

const BASE_CONTRACTS_QV: &str = "\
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

extern fn inspect_buf(p: ptr<const, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
";

const BORROWED_PTHREAD_CREATE_QV: &str = "\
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

extern fn pthread_create(
    thread: ptr<mut, u8>,
    attr: ptr<const, u8>,
    start_routine: fnptr,
    arg: ptr<mut, u8>
) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(thread);
    ensures normal resource_borrowed(attr);
    ensures normal resource_borrowed(start_routine);
    ensures normal resource_borrowed(arg);
    ensures normal resource_return_none();
};
";

const SYNC_CALLBACK_PTHREAD_CREATE_QV: &str = "\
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

extern fn pthread_create(
    thread: ptr<mut, u8>,
    attr: ptr<const, u8>,
    start_routine: fnptr,
    arg: ptr<mut, u8>
) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(thread);
    ensures normal resource_borrowed(attr);
    ensures normal resource_borrowed(start_routine);
    ensures normal resource_borrowed(arg);
    ensures normal resource_callback_invoked(start_routine, arg);
    ensures normal resource_return_none();
};
";

// LLP64-safe declarations: use `__SIZE_TYPE__` instead of `size_t` or plain
// `unsigned long` so parameter widths match `usize` on both LP64 and LLP64.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ q_pthread_t;
char *q_alloc(__SIZE_TYPE__ n);
void q_free(void *p);
void inspect_buf(const void *p);
int pthread_create(
    q_pthread_t *thread,
    const void *attr,
    void *(*start_routine)(void *),
    void *arg
);
void *unmodeled_worker(void *arg);
";

fn load_contracts(qv_source: &str) -> ResourceContracts {
    let sources = BTreeMap::from([(
        "rscm_thread_spawn_libc_callbacks.qv".to_owned(),
        qv_source.to_owned(),
    )]);
    load_resource_contract_sources(&sources)
        .expect("synthetic rscm_thread_spawn_libc_callbacks.qv contracts load")
}

fn analyze_entry(entry: &str, body: &str, qv_source: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let contracts = load_contracts(qv_source);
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

/// Negative control 1: uncontracted `pthread_create(&tid, 0, worker_fn, p)`
/// with an owned allocation `p` must stay fail-closed (`Unknown` when followed
/// by `q_free(p)`, and non-`Safe` when `p` is dropped without freeing).
#[test]
fn uncontracted_pthread_create_with_owned_arg_stays_fail_closed() {
    if !clang_available() {
        return;
    }

    let with_free = "\
static void *worker_fn(void *arg) { return arg; }
void subject(void) {
    q_pthread_t tid = 0;
    char *p = q_alloc(8);
    if (!p) return;
    pthread_create(&tid, 0, worker_fn, p);
    q_free(p);
}";
    let row_with_free = analyze_entry("subject", with_free, BASE_CONTRACTS_QV);
    assert_eq!(
        row_with_free.status,
        AnalysisStatus::Unknown,
        "uncontracted pthread_create with trailing q_free must stay Unknown: {:?}",
        row_with_free.diagnostics
    );
    assert!(
        row_with_free.diagnostics.iter().any(|diagnostic| matches!(
            &diagnostic.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("pthread_create")
        )),
        "expected unsupported diagnostic naming `pthread_create`, got {:?}",
        row_with_free.diagnostics
    );

    let without_free = "\
static void *worker_fn(void *arg) { q_free(arg); return 0; }
void subject(void) {
    q_pthread_t tid = 0;
    char *p = q_alloc(8);
    if (!p) return;
    pthread_create(&tid, 0, worker_fn, p);
}";
    let row_without_free = analyze_entry("subject", without_free, BASE_CONTRACTS_QV);
    assert_ne!(
        row_without_free.status,
        AnalysisStatus::Safe,
        "uncontracted pthread_create must never silently discharge owned arg `p`: {:?}",
        row_without_free.diagnostics
    );
    assert!(
        row_without_free
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(
                &diagnostic.kind,
                LegacyDiagnosticKind::Unsupported { description }
                    if description.contains("pthread_create")
            )),
        "expected unsupported diagnostic naming `pthread_create`, got {:?}",
        row_without_free.diagnostics
    );
}

/// Negative control 2: passing an owned allocation `p` as `arg` to a synthetic
/// `pthread_create` contracted with `resource_borrowed(arg)` without freeing
/// `p` must stay non-`Safe` (never silently discharging `p`).
#[test]
fn borrowed_pthread_create_without_free_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
static void *worker_fn(void *arg) { return arg; }
void subject(void) {
    q_pthread_t tid = 0;
    char *p = q_alloc(8);
    if (!p) return;
    pthread_create(&tid, 0, worker_fn, p);
}";
    let row = analyze_entry("subject", body, BORROWED_PTHREAD_CREATE_QV);
    assert_ne!(
        row.status,
        AnalysisStatus::Safe,
        "borrowed pthread_create without caller q_free must stay non-Safe: {:?}",
        row.diagnostics
    );
    assert!(
        !row.diagnostics.is_empty(),
        "expected diagnostic when owned arg `p` is not released, got {:?}",
        row.diagnostics
    );
}

/// Negative control 3: a synthetic `pthread_create` declared with rule 13u
/// `resource_callback_invoked(start_routine, arg)` must stay fail-closed
/// (never `Safe`) when `worker_fn` is unmodeled/uncontracted, effectful
/// (releases `arg`), or an open function pointer parameter.
#[test]
fn sync_callback_pthread_create_with_unmodeled_or_effectful_worker_stays_non_safe() {
    if !clang_available() {
        return;
    }
    for (label, body) in [
        (
            "unmodeled extern worker with trailing q_free",
            "void subject(void) {\n\
                 q_pthread_t tid = 0;\n\
                 char *p = q_alloc(8);\n\
                 if (!p) return;\n\
                 pthread_create(&tid, 0, unmodeled_worker, p);\n\
                 q_free(p);\n\
             }",
        ),
        (
            "effectful releasing worker without caller q_free",
            "static void *releasing_worker(void *arg) { q_free(arg); return 0; }\n\
             void subject(void) {\n\
                 q_pthread_t tid = 0;\n\
                 char *p = q_alloc(8);\n\
                 if (!p) return;\n\
                 pthread_create(&tid, 0, releasing_worker, p);\n\
             }",
        ),
        (
            "open function pointer formal with trailing q_free",
            "void subject(void *(*cb)(void *)) {\n\
                 q_pthread_t tid = 0;\n\
                 char *p = q_alloc(8);\n\
                 if (!p) return;\n\
                 pthread_create(&tid, 0, cb, p);\n\
                 q_free(p);\n\
             }",
        ),
    ] {
        let row = analyze_entry("subject", body, SYNC_CALLBACK_PTHREAD_CREATE_QV);
        assert_ne!(
            row.status,
            AnalysisStatus::Safe,
            "{label}: rule 13u callback spawn with unmodeled/effectful/open worker must stay non-Safe: {:?}",
            row.diagnostics
        );
        assert!(
            !row.diagnostics.is_empty(),
            "{label}: expected fail-closed diagnostic, got {:?}",
            row.diagnostics
        );
    }
}

/// Positive control 4: direct single-threaded `q_alloc(8)` + `q_free(p)`
/// without unmodeled thread spawn certifies `Safe` and passes certificate
/// recheck.
#[test]
fn positive_control_direct_alloc_then_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void) {
    char *p = q_alloc(8);
    if (!p) return;
    q_free(p);
}";
    let row = analyze_entry("subject", body, BASE_CONTRACTS_QV);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "direct q_alloc(8) + q_free(p) must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Positive control 5: direct single-threaded `q_alloc(8)` + contracted
/// borrowed helper `inspect_buf(p)` + `q_free(p)` certifies `Safe` and passes
/// certificate recheck.
#[test]
fn positive_control_direct_alloc_borrowed_helper_then_free_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
void subject(void) {
    char *p = q_alloc(8);
    if (!p) return;
    inspect_buf(p);
    q_free(p);
}";
    let row = analyze_entry("subject", body, BASE_CONTRACTS_QV);
    assert_eq!(
        row.status,
        AnalysisStatus::Safe,
        "direct q_alloc(8) + borrowed helper + q_free(p) must certify Safe: {:?}",
        row.diagnostics
    );
    assert!(
        row.diagnostics.is_empty(),
        "expected no diagnostics, got {:?}",
        row.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/rscm_thread_spawn_libc_callbacks.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "rscm_thread_spawn_libc_callbacks",
        "per-case",
        "rscm_thread_spawn_libc_callbacks",
        &verdict_lock::canonical_contracts_sha256(&[(
            "rscm_thread_spawn_libc_callbacks.qv",
            BASE_CONTRACTS_QV,
        )]),
        &[
            (
                "uncontracted_pthread_create_with_owned_arg_stays_fail_closed",
                uncontracted_pthread_create_with_owned_arg_stays_fail_closed as fn(),
            ),
            (
                "borrowed_pthread_create_without_free_stays_non_safe",
                borrowed_pthread_create_without_free_stays_non_safe as fn(),
            ),
            (
                "sync_callback_pthread_create_with_unmodeled_or_effectful_worker_stays_non_safe",
                sync_callback_pthread_create_with_unmodeled_or_effectful_worker_stays_non_safe
                    as fn(),
            ),
            (
                "positive_control_direct_alloc_then_free_certifies_safe",
                positive_control_direct_alloc_then_free_certifies_safe as fn(),
            ),
            (
                "positive_control_direct_alloc_borrowed_helper_then_free_certifies_safe",
                positive_control_direct_alloc_borrowed_helper_then_free_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/rscm_thread_spawn_libc_callbacks.verdicts.lock"
    ));
}
