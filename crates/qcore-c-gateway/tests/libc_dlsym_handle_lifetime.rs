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

//! Card **W43-LIBC-DLSYM-HANDLE-LIFETIME** — `dlopen`/`dlsym`/`dlclose`
//! handle custody and symbol-pointer invocation fail-closed conformance suite.
//!
//! Negative fail-closed controls (all stay non-Safe):
//! 1. Leaking a `k_dlopen` handle without calling `k_dlclose` accuses `Leak`
//!    (`Unsafe`).
//! 2. Calling `k_dlsym(h, ...)` after `k_dlclose(h)` accuses
//!    `UseAfterClose { kind: DynamicLibrary }` (`Unsafe`).
//! 3. Invoking a `k_dlsym`-returned function pointer after `k_dlclose(h)` via
//!    a local function-pointer variable stays `Unknown` (never `Safe`).
//! 4. Invoking a `k_dlsym`-returned function pointer after `k_dlclose(h)` via
//!    a direct cast call stays `Unknown` (never `Safe`).
//! 5. Freeing a `k_dlsym`-returned pointer with `q_free` fails closed
//!    (`Unknown` with `UnknownAlias`).
//! 6. Freeing a `k_dlopen` handle with `q_free` accuses
//!    `KindMismatchedRelease` (`dynamic_library` vs. `heap`) and `Leak`
//!    (`Unsafe`).
//!
//! Positive controls (certify `Safe` with certificate recheck):
//! 7. Opening a handle with `k_dlopen`, null-checking, calling `k_dlsym` while
//!    the handle is live, and closing with `k_dlclose`.
//! 8. Performing multiple `k_dlsym` lookups on a live handle before
//!    `k_dlclose`.
//!
//! All C fixtures are strictly LLP64-safe (no plain `long`, no `typedef enum`,
//! no hosted headers). Contracts are synthetic `.qv` test assumptions mirroring
//! `providers/quirin-provider-libc/contracts/libc/dlfcn.qv`.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, ResourceKind,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};

const HANDLE_LIFETIME_CONTRACTS: &str = "\
module contract;

extern fn k_dlopen(file: ptr<const, u8>, mode: i32) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(file);
    ensures normal resource_borrowed(mode);
    ensures normal resource_return_owned(nullable);
    ensures normal resource_return_kind(dynamic_library);
};

extern fn k_dlsym(handle: ptr<mut, u8>, name: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(handle);
    ensures normal resource_borrowed(name);
    ensures normal resource_return_none();
};

extern fn k_dlclose(handle: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_released(handle, nonnull);
    ensures normal resource_kind(handle, dynamic_library);
    ensures normal resource_return_none();
};

extern fn q_free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

// LLP64-safe C declarations: only `const char *`, `void *`, `int` at contract
// positions (no plain `long`, no `typedef enum`, no hosted headers).
const DECLARATIONS: &str = "\
void *k_dlopen(const char *file, int mode);
void *k_dlsym(void *handle, const char *name);
int k_dlclose(void *handle);
void q_free(void *p);
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "libc_dlsym_handle_lifetime.qv".to_owned(),
        HANDLE_LIFETIME_CONTRACTS.to_owned(),
    )]))
    .expect("synthetic dlopen/dlsym/dlclose/q_free .qv contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent libc-dlsym-handle-lifetime test: {reason}");
            false
        }
    }
}

struct SubjectRun {
    status: AnalysisStatus,
    diagnostics: Vec<LegacyDiagnosticKind>,
}

fn analyze_subject(body: &str) -> SubjectRun {
    let source = format!("{DECLARATIONS}\n{body}\n");
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));

    let (status, summary) = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            (AnalysisStatus::Safe, Some(&certificate.summary))
        }
        UnrestrictedLegacyResult::Unsafe(summary) => (AnalysisStatus::Unsafe, Some(summary)),
        UnrestrictedLegacyResult::Unknown { partial, .. } => {
            (AnalysisStatus::Unknown, partial.as_ref())
        }
    };

    let diagnostics = summary
        .and_then(|program| program.functions.get("w"))
        .map(|function| {
            function
                .diagnostics
                .iter()
                .map(|diagnostic| diagnostic.kind.clone())
                .collect()
        })
        .unwrap_or_default();

    SubjectRun {
        status,
        diagnostics,
    }
}

#[test]
fn contracts_pin_dynamic_library_handle_and_untracked_dlsym_return() {
    let loaded = contracts();

    let dlopen = loaded.contract("k_dlopen").expect("k_dlopen declared");
    assert!(matches!(
        dlopen.result,
        ResourceReturnMode::Owned { nullable: true }
    ));
    assert_eq!(dlopen.result_kind, ResourceKind::DynamicLibrary);

    let dlsym = loaded.contract("k_dlsym").expect("k_dlsym declared");
    assert!(matches!(
        dlsym.parameters[0],
        ResourceParameterMode::Borrowed
    ));
    assert!(matches!(
        dlsym.parameters[1],
        ResourceParameterMode::Borrowed
    ));
    assert!(matches!(dlsym.result, ResourceReturnMode::None));

    let dlclose = loaded.contract("k_dlclose").expect("k_dlclose declared");
    assert!(matches!(
        dlclose.parameters[0],
        ResourceParameterMode::Released { nullable: false }
    ));
    assert_eq!(dlclose.parameter_kind(0), ResourceKind::DynamicLibrary);
    assert!(matches!(dlclose.result, ResourceReturnMode::None));

    let q_free = loaded.contract("q_free").expect("q_free declared");
    assert!(matches!(
        q_free.parameters[0],
        ResourceParameterMode::Released { nullable: true }
    ));
    assert_eq!(q_free.parameter_kind(0), ResourceKind::Heap);
}

#[test]
fn leaking_dlopen_handle_accuses_leak_and_is_not_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze_subject(
        "void w(void) { void *h = k_dlopen(\"libplugin.so\", 0); if (!h) return; k_dlsym(h, \"entry\"); }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe);
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "leaking k_dlopen handle must accuse Unsafe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic on unclosed handle, got {:?}",
        run.diagnostics
    );
}

#[test]
fn dlsym_after_dlclose_accuses_use_after_close_and_is_not_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze_subject(
        "void w(void) { void *h = k_dlopen(\"libplugin.so\", 0); if (!h) return; k_dlclose(h); k_dlsym(h, \"entry\"); }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe);
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "k_dlsym after k_dlclose must accuse Unsafe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::UseAfterClose {
                kind: ResourceKind::DynamicLibrary,
                ..
            }
        )),
        "expected UseAfterClose(DynamicLibrary) diagnostic, got {:?}",
        run.diagnostics
    );
}

#[test]
fn invoking_dlsym_fn_ptr_local_after_dlclose_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze_subject(
        "typedef void (*plugin_fn_t)(void);
void w(void) {
    void *h = k_dlopen(\"libplugin.so\", 0);
    plugin_fn_t fn;
    if (!h) return;
    fn = (plugin_fn_t)k_dlsym(h, \"entry\");
    k_dlclose(h);
    if (fn) {
        fn();
    }
}",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "invoking a k_dlsym-returned function pointer after k_dlclose must never certify Safe: {:?}",
        run.diagnostics
    );
}

#[test]
fn invoking_dlsym_fn_ptr_cast_after_dlclose_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze_subject(
        "typedef void (*plugin_fn_t)(void);
void w(void) {
    void *h = k_dlopen(\"libplugin.so\", 0);
    void *sym;
    if (!h) return;
    sym = k_dlsym(h, \"entry\");
    k_dlclose(h);
    if (sym) {
        ((plugin_fn_t)sym)();
    }
}",
    );
    assert_ne!(
        run.status,
        AnalysisStatus::Safe,
        "invoking a cast k_dlsym pointer after k_dlclose must never certify Safe: {:?}",
        run.diagnostics
    );
}

#[test]
fn freeing_dlsym_result_with_q_free_fails_closed() {
    if !clang_available() {
        return;
    }
    let run = analyze_subject(
        "void w(void) { void *h = k_dlopen(\"libplugin.so\", 0); void *sym; if (!h) return; sym = k_dlsym(h, \"entry\"); q_free(sym); k_dlclose(h); }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe);
    assert_eq!(
        run.status,
        AnalysisStatus::Unknown,
        "q_free(sym) on a k_dlsym result must fail closed as Unknown: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::UnknownAlias { variable } if variable == "sym"
        )),
        "expected UnknownAlias(sym) diagnostic, got {:?}",
        run.diagnostics
    );
}

#[test]
fn freeing_dlopen_handle_with_q_free_accuses_kind_mismatch() {
    if !clang_available() {
        return;
    }
    let run = analyze_subject(
        "void w(void) { void *h = k_dlopen(\"libplugin.so\", 0); if (!h) return; q_free(h); }",
    );
    assert_ne!(run.status, AnalysisStatus::Safe);
    assert_eq!(
        run.status,
        AnalysisStatus::Unsafe,
        "q_free(h) on a k_dlopen handle must accuse Unsafe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.iter().any(|kind| matches!(
            kind,
            LegacyDiagnosticKind::KindMismatchedRelease {
                acquired: ResourceKind::DynamicLibrary,
                released: ResourceKind::Heap,
                ..
            }
        )),
        "expected KindMismatchedRelease(DynamicLibrary <- Heap), got {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics
            .iter()
            .any(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic alongside kind mismatch, got {:?}",
        run.diagnostics
    );
}

#[test]
fn guarded_dlopen_dlsym_dlclose_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze_subject(
        "void w(void) { void *h = k_dlopen(\"libplugin.so\", 0); void *sym; if (!h) return; sym = k_dlsym(h, \"entry\"); k_dlclose(h); }",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "guarded k_dlopen -> k_dlsym -> k_dlclose must certify Safe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.is_empty(),
        "expected zero diagnostics on positive control, got {:?}",
        run.diagnostics
    );
}

#[test]
fn guarded_dlopen_multiple_dlsym_and_dlclose_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = analyze_subject(
        "void w(void) { void *h = k_dlopen(\"libplugin.so\", 0); void *s1; void *s2; if (!h) return; s1 = k_dlsym(h, \"init\"); s2 = k_dlsym(h, \"fini\"); k_dlclose(h); }",
    );
    assert_eq!(
        run.status,
        AnalysisStatus::Safe,
        "guarded k_dlopen -> multiple k_dlsym -> k_dlclose must certify Safe: {:?}",
        run.diagnostics
    );
    assert!(
        run.diagnostics.is_empty(),
        "expected zero diagnostics on multiple-lookup positive control, got {:?}",
        run.diagnostics
    );
}

/// Every case above, replayed and pinned by
/// `locks/libc_dlsym_handle_lifetime.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "libc_dlsym_handle_lifetime",
        "w",
        "libc_dlsym_handle_lifetime",
        &verdict_lock::canonical_contracts_sha256(&[(
            "libc_dlsym_handle_lifetime.qv",
            HANDLE_LIFETIME_CONTRACTS,
        )]),
        &[
            (
                "contracts_pin_dynamic_library_handle_and_untracked_dlsym_return",
                contracts_pin_dynamic_library_handle_and_untracked_dlsym_return as fn(),
            ),
            (
                "leaking_dlopen_handle_accuses_leak_and_is_not_safe",
                leaking_dlopen_handle_accuses_leak_and_is_not_safe as fn(),
            ),
            (
                "dlsym_after_dlclose_accuses_use_after_close_and_is_not_safe",
                dlsym_after_dlclose_accuses_use_after_close_and_is_not_safe as fn(),
            ),
            (
                "invoking_dlsym_fn_ptr_local_after_dlclose_stays_non_safe",
                invoking_dlsym_fn_ptr_local_after_dlclose_stays_non_safe as fn(),
            ),
            (
                "invoking_dlsym_fn_ptr_cast_after_dlclose_stays_non_safe",
                invoking_dlsym_fn_ptr_cast_after_dlclose_stays_non_safe as fn(),
            ),
            (
                "freeing_dlsym_result_with_q_free_fails_closed",
                freeing_dlsym_result_with_q_free_fails_closed as fn(),
            ),
            (
                "freeing_dlopen_handle_with_q_free_accuses_kind_mismatch",
                freeing_dlopen_handle_with_q_free_accuses_kind_mismatch as fn(),
            ),
            (
                "guarded_dlopen_dlsym_dlclose_certifies_safe",
                guarded_dlopen_dlsym_dlclose_certifies_safe as fn(),
            ),
            (
                "guarded_dlopen_multiple_dlsym_and_dlclose_certifies_safe",
                guarded_dlopen_multiple_dlsym_and_dlclose_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/libc_dlsym_handle_lifetime.verdicts.lock"
    ));
}
