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

//! Card LIBC-PTHREAD-TRYLOCK-CUSTODY (contract spec C04.10, constraint 27,
//! gateway rule 10q as amended): positive and negative custody tests for the
//! custody-only `pthread_mutex_trylock` declaration in `libc/pthread_mutex.qv`.
//!
//! Uses synthetic LLP64-safe declarations (`__SIZE_TYPE__`, no hosted headers)
//! so the tests run identically on Linux (LP64) and Windows (LLP64).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyProgramSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::{load_resource_contract_sources, thread_sync_obligations};

const PTHREAD_MUTEX_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/pthread_mutex.qv");
const PTHREAD_SYNC_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/pthread_sync.qv");
const MEMORY_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent LIBC-PTHREAD-TRYLOCK-CUSTODY test: {reason}");
            false
        }
    }
}

fn load_contracts(include_pthread_mutex: bool) -> ResourceContracts {
    let mut files = BTreeMap::from([
        ("libc/memory.qv".to_owned(), MEMORY_QV.to_owned()),
        (
            "libc/pthread_sync.qv".to_owned(),
            PTHREAD_SYNC_QV.to_owned(),
        ),
    ]);
    if include_pthread_mutex {
        files.insert(
            "libc/pthread_mutex.qv".to_owned(),
            PTHREAD_MUTEX_QV.to_owned(),
        );
    }
    load_resource_contract_sources(&files).expect("libc contract modules load")
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            partial.as_ref().expect("partial summary present")
        }
    }
}

fn function_status_and_diags(
    source: &str,
    entry: &str,
    contracts: &ResourceContracts,
) -> (AnalysisStatus, Vec<String>) {
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .expect("clang accepts LLP64-safe synthetic C fixture");
    let summary = summary_of(&outcome);
    let func = summary
        .functions
        .get(entry)
        .unwrap_or_else(|| panic!("function `{entry}` missing from summary"));
    let diags = func
        .diagnostics
        .iter()
        .map(|d| format!("{:?}", d.kind))
        .collect::<Vec<_>>();
    verdict_lock::record_running_case(
        &format!("// entry: {entry}\n{source}"),
        &format!("{:?}", func.status),
        diags.clone(),
    );
    (func.status, diags)
}

// Synthetic LLP64-safe declarations (no hosted headers; `__SIZE_TYPE__` for `size_t`).
const PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef union { int __data; char __size[40]; } pthread_mutex_t;
struct timespec { long long tv_sec; long long tv_nsec; };
struct holder { pthread_mutex_t lock; int value; };
extern void *malloc(size_t n);
extern void free(void *p);
extern int pthread_mutex_trylock(pthread_mutex_t *mutex);
extern int pthread_mutex_timedlock(pthread_mutex_t *mutex, const struct timespec *abstime);
";

#[test]
fn pthread_mutex_trylock_is_custody_only_and_carries_no_thread_sync_obligation() {
    let files = BTreeMap::from([
        (
            "libc/pthread_mutex.qv".to_owned(),
            PTHREAD_MUTEX_QV.to_owned(),
        ),
        (
            "libc/pthread_sync.qv".to_owned(),
            PTHREAD_SYNC_QV.to_owned(),
        ),
    ]);
    let contracts = load_resource_contract_sources(&files).expect("modules load");
    assert!(
        contracts.contract("pthread_mutex_trylock").is_some(),
        "pthread_mutex_trylock must be declared in libc/pthread_mutex.qv"
    );
    assert!(
        contracts.contract("pthread_mutex_timedlock").is_none(),
        "pthread_mutex_timedlock must remain undeclared under C04.10"
    );

    let sync = thread_sync_obligations(&files).expect("thread_sync_obligations parses");
    assert!(
        !sync.contains_key("pthread_mutex_trylock"),
        "custody-only pthread_mutex_trylock must not carry a resource_thread_sync obligation"
    );
}

#[test]
fn pthread_mutex_trylock_custody_positive_and_negative() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(true);

    // Positive 1: borrowed caller-owned pointer parameter.
    let src_param = format!(
        "{PRELUDE}\nint trylock_param(pthread_mutex_t *m) {{ return pthread_mutex_trylock(m); }}\n"
    );
    let (status, diags) = function_status_and_diags(&src_param, "trylock_param", &contracts);
    assert_eq!(status, AnalysisStatus::Safe, "param: {diags:?}");
    assert!(diags.is_empty(), "param: {diags:?}");

    // Positive 2: borrowed struct member (`&h->lock`), matching Fluent Bit's call shape.
    let src_member = format!(
        "{PRELUDE}\nint trylock_member(struct holder *h) {{ return pthread_mutex_trylock(&h->lock); }}\n"
    );
    let (status, diags) = function_status_and_diags(&src_member, "trylock_member", &contracts);
    assert_eq!(status, AnalysisStatus::Safe, "member: {diags:?}");
    assert!(diags.is_empty(), "member: {diags:?}");

    // Positive 3: heap-allocated mutex borrowed by trylock and then freed.
    let src_heap_ok = format!(
        "{PRELUDE}\nint trylock_heap_ok(void) {{\n\
         pthread_mutex_t *m = (pthread_mutex_t *)malloc(sizeof(pthread_mutex_t));\n\
         if (!m) return -1;\n\
         int rc = pthread_mutex_trylock(m);\n\
         free(m);\n\
         return rc;\n\
         }}\n"
    );
    let (status, diags) = function_status_and_diags(&src_heap_ok, "trylock_heap_ok", &contracts);
    assert_eq!(status, AnalysisStatus::Safe, "heap_ok: {diags:?}");
    assert!(diags.is_empty(), "heap_ok: {diags:?}");

    // Negative 1: heap-allocated mutex leaked after trylock (borrowing does not release).
    let src_heap_leak = format!(
        "{PRELUDE}\nint trylock_heap_leak(void) {{\n\
         pthread_mutex_t *m = (pthread_mutex_t *)malloc(sizeof(pthread_mutex_t));\n\
         if (!m) return -1;\n\
         return pthread_mutex_trylock(m);\n\
         }}\n"
    );
    let (status, diags) =
        function_status_and_diags(&src_heap_leak, "trylock_heap_leak", &contracts);
    assert_ne!(status, AnalysisStatus::Safe, "leak must not be Safe");
    assert!(
        diags.iter().any(|d| d.contains("Leak")),
        "expected Leak diagnostic, got: {diags:?}"
    );

    // Negative 2: use-after-free passing freed mutex to trylock.
    let src_uaf = format!(
        "{PRELUDE}\nint trylock_uaf(void) {{\n\
         pthread_mutex_t *m = malloc(sizeof(pthread_mutex_t));\n\
         if (!m) return -1;\n\
         free(m);\n\
         return pthread_mutex_trylock(m);\n\
         }}\n"
    );
    let (status, diags) = function_status_and_diags(&src_uaf, "trylock_uaf", &contracts);
    assert_ne!(status, AnalysisStatus::Safe, "UAF must not be Safe");
    assert!(
        diags
            .iter()
            .any(|d| d.contains("UseAfterRelease") || d.contains("UnknownAlias")),
        "expected UseAfterRelease or UnknownAlias diagnostic, got: {diags:?}"
    );
}

#[test]
fn pthread_mutex_trylock_withdrawn_without_module_and_timedlock_stays_undeclared() {
    if !clang_available() {
        return;
    }

    // Without libc/pthread_mutex.qv, trylock fails closed as uncontracted.
    let without_mutex = load_contracts(false);
    let src_trylock = format!(
        "{PRELUDE}\nint trylock_uncontracted(pthread_mutex_t *m) {{ return pthread_mutex_trylock(m); }}\n"
    );
    let (status, diags) =
        function_status_and_diags(&src_trylock, "trylock_uncontracted", &without_mutex);
    assert_eq!(status, AnalysisStatus::Unknown, "withdrawn: {diags:?}");
    assert!(
        diags
            .iter()
            .any(|d| d.contains("call to uncontracted function `pthread_mutex_trylock`")),
        "expected uncontracted refusal, got: {diags:?}"
    );

    // Even with libc/pthread_mutex.qv loaded, pthread_mutex_timedlock remains undeclared.
    let with_mutex = load_contracts(true);
    let src_timedlock = format!(
        "{PRELUDE}\nint timedlock_uncontracted(pthread_mutex_t *m, const struct timespec *ts) {{\n\
         return pthread_mutex_timedlock(m, ts);\n\
         }}\n"
    );
    let (status, diags) =
        function_status_and_diags(&src_timedlock, "timedlock_uncontracted", &with_mutex);
    assert_eq!(status, AnalysisStatus::Unknown, "timedlock: {diags:?}");
    assert!(
        diags
            .iter()
            .any(|d| d.contains("call to uncontracted function `pthread_mutex_timedlock`")),
        "expected timedlock uncontracted refusal, got: {diags:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/libc_pthread_trylock_custody.verdicts.lock`. The inline assertions stay as
/// written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "libc_pthread_trylock_custody",
        "each fixture entry",
        "libc_pthread_trylock_custody",
        &verdict_lock::canonical_contracts_sha256(&[
            ("libc/memory.qv", MEMORY_QV),
            ("libc/pthread_sync.qv", PTHREAD_SYNC_QV),
            ("libc/pthread_mutex.qv", PTHREAD_MUTEX_QV),
        ]),
        &[
            (
                "pthread_mutex_trylock_is_custody_only_and_carries_no_thread_sync_obligation",
                pthread_mutex_trylock_is_custody_only_and_carries_no_thread_sync_obligation
                    as fn(),
            ),
            (
                "pthread_mutex_trylock_custody_positive_and_negative",
                pthread_mutex_trylock_custody_positive_and_negative as fn(),
            ),
            (
                "pthread_mutex_trylock_withdrawn_without_module_and_timedlock_stays_undeclared",
                pthread_mutex_trylock_withdrawn_without_module_and_timedlock_stays_undeclared
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/libc_pthread_trylock_custody.verdicts.lock"
    ));
}
