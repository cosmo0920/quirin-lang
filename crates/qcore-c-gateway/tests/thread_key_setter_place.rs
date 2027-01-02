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

//! Card CG25-THREAD-KEY-SETTER-PLACE: admit `pthread_setspecific(k, val)` on a
//! tracked automatic `pthread_key_t k` (created by `pthread_key_create(&k, 0)`
//! and deleted by `pthread_key_delete(k)`), while staying fail-closed on
//! uninitialized/uncertified keys, use-after-close, leaked/held owned values,
//! missing deletes, and untracked keys.
//!
//! Lean parity: `QCore.ThreadKeySetterPlace` (`proof/AuditThreadKeySetterPlace.lean`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const STDLIB: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/stdlib.qv");
const THREADS: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/threads.qv");

const DECLARATIONS: &str = "\
typedef unsigned int pthread_key_t;
extern void *malloc(__SIZE_TYPE__ size);
extern void free(void *ptr);
extern int pthread_key_create(pthread_key_t *__key, void (*__destr_function)(void *));
extern int pthread_key_delete(pthread_key_t __key);
extern void *pthread_getspecific(pthread_key_t __key);
extern int pthread_setspecific(pthread_key_t __key, const void *__pointer);
pthread_key_t file_key;
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("libc/stdlib.qv".to_owned(), STDLIB.to_owned()),
        ("libc/threads.qv".to_owned(), THREADS.to_owned()),
    ]))
    .expect("libc stdlib and threads modules load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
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
    fn refused(&self, fragment: &str) -> bool {
        self.diagnostics.iter().any(|kind| {
            matches!(kind, LegacyDiagnosticKind::Unsupported { description } if description.contains(fragment))
        })
    }

    fn has(&self, wanted: fn(&LegacyDiagnosticKind) -> bool) -> bool {
        self.diagnostics.iter().any(wanted)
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

const UNCERTIFIED: &str =
    "use of thread key `k` not certified by its creation status (rule 11v (7))";

/// Positive: setting NULL (`0` or `(void *)0`), a string literal, or an
/// untracked caller formal `val` on a certified automatic key, then deleting
/// the key, is `Safe` and its certificate rechecks.
#[test]
fn setting_custody_free_value_on_certified_automatic_key_is_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific(k, 0); pthread_key_delete(k); } }",
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific(k, (void *)0); pthread_key_delete(k); } }",
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific(k, \"value\"); pthread_key_delete(k); } }",
        "void subject(void *val) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific(k, val); pthread_key_delete(k); } }",
        "void subject(void *val) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific((k), val); pthread_key_delete(k); } }",
        "void subject(void *val) { pthread_key_t k; int rc; void *v; \
         rc = pthread_key_create(&k, 0); if (rc == 0) { pthread_setspecific(k, val); \
         v = pthread_getspecific(k); (void) v; pthread_key_delete(k); } }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Safe, "{source}: {run:?}");
    }
}

/// Negative fail-closed: `pthread_setspecific(k, ...)` after
/// `pthread_key_delete(k)` is a `use_after_close` candidate (`Unsafe`,
/// never `Safe`).
#[test]
fn setter_after_delete_is_use_after_close() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_key_delete(k); pthread_setspecific(k, 0); } }",
        "void subject(void *val) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_key_delete(k); pthread_setspecific(k, val); } }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
        assert!(
            run.has(|kind| matches!(
                kind,
                LegacyDiagnosticKind::UseAfterClose {
                    kind: qcore_schemas::contract::ResourceKind::ThreadKey,
                    ..
                }
            )),
            "{source}: {run:?}"
        );
    }
}

/// Negative fail-closed: `pthread_setspecific(k, 0)` on an uninitialized key
/// (never created, before `pthread_key_create`, before the status test, or on
/// the failure edge) is refused (`Unknown`, never `Safe`).
#[test]
fn setter_on_uninitialized_or_uncertified_key_is_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { pthread_key_t k; pthread_setspecific(k, 0); }",
        "void subject(void) { pthread_key_t k; int rc; pthread_setspecific(k, 0); \
         rc = pthread_key_create(&k, 0); if (rc == 0) { pthread_key_delete(k); } }",
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         pthread_setspecific(k, 0); if (rc == 0) { pthread_key_delete(k); } }",
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc != 0) { pthread_setspecific(k, 0); return; } pthread_key_delete(k); }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
        assert!(run.refused(UNCERTIFIED), "{source}: {run:?}");
    }
}

/// Negative fail-closed: storing an owned allocation into TLS without release
/// leaks (`Unsafe`), and freeing it while the key still holds it is refused
/// (`retention-released-while-held`, `Unknown`). Neither is `Safe`.
#[test]
fn setter_with_owned_allocation_is_not_safe() {
    if !clang_available() {
        return;
    }
    let leaked = run(
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { void *owned_p = malloc(16); if (owned_p) { \
         pthread_setspecific(k, owned_p); } pthread_key_delete(k); } }",
    );
    assert_ne!(leaked.status, AnalysisStatus::Safe, "{leaked:?}");
    assert!(
        leaked.has(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
            || leaked.refused("retention-undecided"),
        "{leaked:?}"
    );

    let freed_while_held = run(
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { void *owned_p = malloc(16); if (owned_p) { \
         pthread_setspecific(k, owned_p); free(owned_p); } pthread_key_delete(k); } }",
    );
    assert_ne!(
        freed_while_held.status,
        AnalysisStatus::Safe,
        "{freed_while_held:?}"
    );
    assert!(
        freed_while_held.refused("retention-released-while-held")
            || freed_while_held.refused("retention-undecided"),
        "{freed_while_held:?}"
    );
}

/// Negative fail-closed: missing `pthread_key_delete(k)` after
/// `pthread_setspecific(k, ...)` is a `leak` candidate (`Unsafe`, never `Safe`).
#[test]
fn missing_delete_after_setter_is_a_leak_candidate() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific(k, 0); } }",
        "void subject(void *val) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific(k, val); } }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Unsafe, "{source}: {run:?}");
        assert!(
            run.has(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
            "{source}: {run:?}"
        );
    }
}

/// Negative fail-closed: stray or uncarried spellings of `k` at
/// `pthread_setspecific` still refuse (`Unknown`), and untracked keys keep
/// their `global` retention reading.
#[test]
fn stray_spellings_and_untracked_keys_stay_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific(k + 0, 0); pthread_key_delete(k); } }",
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { pthread_setspecific(k, &k); pthread_key_delete(k); } }",
        "void subject(void) { pthread_key_t k; int rc = pthread_key_create(&k, 0); \
         if (rc == 0) { (void) pthread_setspecific(k, 0); pthread_key_delete(k); } }",
    ] {
        let run = run(source);
        assert_eq!(run.status, AnalysisStatus::Unknown, "{source}: {run:?}");
    }

    let static_formal = run("void subject(void *val) { pthread_setspecific(file_key, val); }");
    assert_eq!(
        static_formal.status,
        AnalysisStatus::Pending,
        "{static_formal:?}"
    );
    assert!(
        static_formal.refused("retention-undecided"),
        "{static_formal:?}"
    );

    let static_null = run("void subject(void) { pthread_setspecific(file_key, 0); }");
    assert_eq!(static_null.status, AnalysisStatus::Safe, "{static_null:?}");
}

/// Every case above, replayed and pinned by
/// `locks/thread_key_setter_place.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "thread_key_setter_place",
        "subject",
        "thread_key_setter_place",
        &verdict_lock::canonical_contracts_sha256(&[
            ("libc/stdlib.qv", STDLIB),
            ("libc/threads.qv", THREADS),
        ]),
        &[
            (
                "setting_custody_free_value_on_certified_automatic_key_is_safe",
                setting_custody_free_value_on_certified_automatic_key_is_safe as fn(),
            ),
            (
                "setter_after_delete_is_use_after_close",
                setter_after_delete_is_use_after_close as fn(),
            ),
            (
                "setter_on_uninitialized_or_uncertified_key_is_refused",
                setter_on_uninitialized_or_uncertified_key_is_refused as fn(),
            ),
            (
                "setter_with_owned_allocation_is_not_safe",
                setter_with_owned_allocation_is_not_safe as fn(),
            ),
            (
                "missing_delete_after_setter_is_a_leak_candidate",
                missing_delete_after_setter_is_a_leak_candidate as fn(),
            ),
            (
                "stray_spellings_and_untracked_keys_stay_fail_closed",
                stray_spellings_and_untracked_keys_stay_fail_closed as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/thread_key_setter_place.verdicts.lock"));
}
