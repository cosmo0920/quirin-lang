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

//! Card **CG25-DLSYM-SYMBOL-LIFETIME** — `dlopen`/`dlsym`/`dlclose` handle
//! custody vs. untracked `dlsym` symbol lifetime.
//!
//! Audits the real `providers/quirin-provider-libc/contracts/libc/dlfcn.qv`
//! declarations alongside a minimal `free` release contract:
//! - `dlopen` returns an owned nullable `dynamic_library` handle.
//! - `dlclose` releases a non-null `dynamic_library` handle.
//! - `dlsym` borrows the handle (`resource_borrowed(handle)`) and returns an
//!   untracked symbol pointer (`resource_return_none()`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` where needed, no plain `long`,
//! no `typedef enum`, no hosted headers, one `w` function per source).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary, ResourceContracts,
    ResourceKind, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract::{ResourceParameterMode, ResourceReturnMode};

const DLFCN_CONTRACTS: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/dlfcn.qv");

const FREE_CONTRACT: &str = "\
module contract;

extern fn free(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_released(p, nullable);
    ensures normal resource_return_none();
};
";

/// LLP64-safe C declarations matching `libc/dlfcn.qv` and `free` (no plain
/// `long`, no `typedef enum`, no hosted headers).
const DECLARATIONS: &str = "\
void *dlopen(const char *file, int mode); \
int dlclose(void *handle); \
void *dlsym(void *handle, const char *name); \
void free(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("libc/dlfcn.qv".to_owned(), DLFCN_CONTRACTS.to_owned()),
        ("stdlib_free.qv".to_owned(), FREE_CONTRACT.to_owned()),
    ]))
    .expect("libc/dlfcn.qv and free contract load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent dlsym-symbol-lifetime test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS} {body}");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no projection at all: {other:?}"),
    }
}

fn key(kind: &LegacyDiagnosticKind) -> String {
    match kind {
        LegacyDiagnosticKind::UnknownAlias { variable } => format!("unknown_alias:{variable}"),
        LegacyDiagnosticKind::Leak { .. } => "leak".to_owned(),
        LegacyDiagnosticKind::DoubleRelease { .. } => "double_release".to_owned(),
        LegacyDiagnosticKind::ReleaseAfterEscape { .. } => "release_after_escape".to_owned(),
        LegacyDiagnosticKind::CustodyConflict { .. } => "custody_conflict".to_owned(),
        LegacyDiagnosticKind::InvalidRelease { .. } => "invalid_release".to_owned(),
        LegacyDiagnosticKind::UseAfterRelease { .. } => "use_after_release".to_owned(),
        LegacyDiagnosticKind::KindMismatchedRelease {
            acquired, released, ..
        } => format!(
            "kind_mismatched_release:{}<-{}",
            acquired.spelling(),
            released.spelling()
        ),
        LegacyDiagnosticKind::UseAfterClose { kind, .. } => {
            format!("use_after_close:{}", kind.spelling())
        }
        LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
    }
}

fn outcome(body: &str) -> (&'static str, Vec<String>) {
    let result = analyze(body);
    let status = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    };
    let function = program(&result)
        .functions
        .get("w")
        .unwrap_or_else(|| panic!("missing function `w`"));
    let mut keys = function
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (status, keys)
}

fn expect(label: &str, body: &str, status: &str, vector: &[&str]) {
    let (measured, keys) = outcome(body);
    assert_eq!(
        (
            measured,
            keys.iter().map(String::as_str).collect::<Vec<_>>()
        ),
        (status, vector.to_vec()),
        "{label}\n{body}"
    );
}

#[test]
fn dlfcn_contracts_pin_handle_kind_and_untracked_dlsym_return() {
    let loaded = contracts();

    let dlopen = loaded.contract("dlopen").expect("dlopen declared");
    assert!(matches!(
        dlopen.result,
        ResourceReturnMode::Owned { nullable: true }
    ));
    assert_eq!(dlopen.result_kind, ResourceKind::DynamicLibrary);

    let dlclose = loaded.contract("dlclose").expect("dlclose declared");
    assert!(matches!(
        dlclose.parameters[0],
        ResourceParameterMode::Released { nullable: false }
    ));
    assert_eq!(dlclose.parameter_kind(0), ResourceKind::DynamicLibrary);
    assert!(matches!(dlclose.result, ResourceReturnMode::None));

    let dlsym = loaded.contract("dlsym").expect("dlsym declared");
    assert!(matches!(
        dlsym.parameters[0],
        ResourceParameterMode::Borrowed
    ));
    assert!(matches!(
        dlsym.parameters[1],
        ResourceParameterMode::Borrowed
    ));
    assert!(matches!(dlsym.result, ResourceReturnMode::None));
}

#[test]
fn dlsym_after_dlclose_accuses_use_after_close() {
    if !clang_available() {
        return;
    }
    expect(
        "dlsym(h, \"fn\") after dlclose(h)",
        "void w(void) { void *h = dlopen(\"lib.so\", 0); if (!h) return; dlclose(h); dlsym(h, \"fn\"); }",
        "Unsafe",
        &["unknown_alias:h", "use_after_close:dynamic_library"],
    );
}

#[test]
fn free_on_dlopen_handle_accuses_kind_mismatched_release() {
    if !clang_available() {
        return;
    }
    expect(
        "free(h) on a dlopen handle",
        "void w(void) { void *h = dlopen(\"lib.so\", 0); if (!h) return; free(h); }",
        "Unsafe",
        &["kind_mismatched_release:dynamic_library<-heap", "leak"],
    );
}

#[test]
fn missing_dlclose_accuses_leak() {
    if !clang_available() {
        return;
    }
    expect(
        "missing dlclose(h)",
        "void w(void) { void *h = dlopen(\"lib.so\", 0); if (!h) return; dlsym(h, \"fn\"); }",
        "Unsafe",
        &["leak"],
    );
}

#[test]
fn free_on_dlsym_return_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = "void w(void) { void *h = dlopen(\"lib.so\", 0); void *sym; if (!h) return; sym = dlsym(h, \"fn\"); free(sym); dlclose(h); }";
    let (status, keys) = outcome(body);
    assert_eq!(
        status, "Unknown",
        "free(sym) must refuse fail-closed: {keys:?}"
    );
    assert!(
        keys.iter().any(|k| k == "unknown_alias:sym"),
        "expected unknown_alias:sym on untracked dlsym return, got {keys:?}"
    );
}

#[test]
fn guarded_dlopen_dlsym_dlclose_is_safe_with_certificate_recheck() {
    if !clang_available() {
        return;
    }
    expect(
        "safe control: dlopen -> null check -> dlsym -> dlclose",
        "void w(void) { void *h = dlopen(\"lib.so\", 0); void *sym; if (!h) return; sym = dlsym(h, \"fn\"); dlclose(h); }",
        "Safe",
        &[],
    );
}

/// Every case above, replayed and pinned by
/// `locks/dlsym_symbol_lifetime.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "dlsym_symbol_lifetime",
        "w",
        "dlsym_symbol_lifetime",
        &verdict_lock::canonical_contracts_sha256(&[
            ("libc/dlfcn.qv", DLFCN_CONTRACTS),
            ("stdlib_free.qv", FREE_CONTRACT),
        ]),
        &[
            (
                "dlfcn_contracts_pin_handle_kind_and_untracked_dlsym_return",
                dlfcn_contracts_pin_handle_kind_and_untracked_dlsym_return as fn(),
            ),
            (
                "dlsym_after_dlclose_accuses_use_after_close",
                dlsym_after_dlclose_accuses_use_after_close as fn(),
            ),
            (
                "free_on_dlopen_handle_accuses_kind_mismatched_release",
                free_on_dlopen_handle_accuses_kind_mismatched_release as fn(),
            ),
            (
                "missing_dlclose_accuses_leak",
                missing_dlclose_accuses_leak as fn(),
            ),
            (
                "free_on_dlsym_return_refuses_fail_closed",
                free_on_dlsym_return_refuses_fail_closed as fn(),
            ),
            (
                "guarded_dlopen_dlsym_dlclose_is_safe_with_certificate_recheck",
                guarded_dlopen_dlsym_dlclose_is_safe_with_certificate_recheck as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/dlsym_symbol_lifetime.verdicts.lock"));
}
