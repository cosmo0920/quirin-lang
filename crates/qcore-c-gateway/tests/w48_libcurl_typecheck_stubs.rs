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

//! Card `W48-LIBCURL-TYPECHECK-STUBS` (Batch 87):
//! verifies fail-closed enforcement for libcurl's `typecheck-gcc.h` warning
//! stubs (`_curl_easy_setopt_err_*`, `Wcurl_easy_setopt_err_*`,
//! `Wcurl_easy_getinfo_err_*`) and the `curl_easy_setopt` / `curl_easy_getinfo`
//! GCC statement-expression (`({ ... })`) macro wrappers:
//!
//! * **Undeclared warning stubs:** calling an uncontracted
//!   `_curl_easy_setopt_err_*` / `Wcurl_easy_setopt_err_*` /
//!   `Wcurl_easy_getinfo_err_*` declaration stays fail-closed `Unknown`.
//! * **`CURLWARNING` empty-asm `static void` stub body:** libcurl 8.18.0's
//!   `static void __attribute__((__warning__(...))) __attribute__((__unused__))
//!   __attribute__((__noinline__)) id(void) { __asm__(""); }` body fails closed
//!   on inline assembly (`Unknown`), publishes no W4 summary, and keeps every
//!   caller `Unknown` without optimistic fallback.
//! * **`typecheck-gcc.h` `({ ... })` macro wrapper:** expanding
//!   `__extension__({ if (__builtin_constant_p(opt)) { ... stub(); }
//!   curl_easy_setopt(...); })` in either an admitted Route G position
//!   (assignment/initializer) or an unadmitted position (condition operand)
//!   stays fail-closed `Unknown`, even when the underlying `curl_easy_setopt`
//!   carries a contract.
//! * **Direct contracted call (e.g. `CURL_DISABLE_TYPECHECK`):** a direct call
//!   to a contracted `curl_easy_setopt` / `curl_easy_getinfo` with clean
//!   custody certifies `Safe` (and its certificate independently rechecks).
//! * **Custody leak detection preserved:** leaking an owned allocation around
//!   a direct contracted `curl_easy_setopt` call is reported `Unsafe` (`Leak`),
//!   while releasing it through a `resource_released(p, nonnull)` contract
//!   certifies `Safe`.
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! `-> unit` and `ptr<mut, u8>` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionScope,
    LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32` on both models.
const BASE_DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *alloc_handle(size_t size);
void release_handle(void *p);
int curl_easy_setopt_i32(void *handle, int option, int value);
int curl_easy_getinfo_i32(void *handle, int info, void *out);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn alloc_handle(size: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(size);
    ensures normal resource_return_owned(nullable);
};

extern fn release_handle(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn curl_easy_setopt_i32(handle: ptr<mut, u8>, option: i32, value: i32) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(handle);
    ensures normal resource_borrowed(option);
    ensures normal resource_borrowed(value);
    ensures normal resource_return_none();
};

extern fn curl_easy_getinfo_i32(handle: ptr<mut, u8>, info: i32, out: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(handle);
    ensures normal resource_borrowed(info);
    ensures normal resource_borrowed(out);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "libcurl/typecheck_stubs_test.qv".to_owned(),
        TEST_CONTRACTS.to_owned(),
    )]))
    .expect("test contract module loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W48-LIBCURL-TYPECHECK-STUBS test: {reason}");
            false
        }
    }
}

fn analyze(body: &str, entry: &str, contracts: &ResourceContracts) -> LegacyFunctionSummary {
    let source = format!("{BASE_DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("Safe certificate independently rechecks");
            certificate.summary.functions[entry].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions[entry].clone(),
        other => panic!("missing fixture summary for `{entry}`: {other:?}"),
    }
}

#[test]
fn undeclared_typecheck_warning_stubs_stay_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
void _curl_easy_setopt_err_long(void);
void Wcurl_easy_getinfo_err_long(void);

int caller_setopt_stub(void)
{
    void *h = alloc_handle(32);
    if (!h) {
        return 1;
    }
    _curl_easy_setopt_err_long();
    int rc = curl_easy_setopt_i32(h, 42, 1);
    release_handle(h);
    return rc;
}

int caller_getinfo_stub(void)
{
    void *h = alloc_handle(32);
    if (!h) {
        return 1;
    }
    Wcurl_easy_getinfo_err_long();
    int rc = curl_easy_getinfo_i32(h, 7, h);
    release_handle(h);
    return rc;
}
"#;
    let setopt_summary = analyze(body, "caller_setopt_stub", &loaded);
    assert_eq!(
        setopt_summary.status,
        AnalysisStatus::Unknown,
        "undeclared _curl_easy_setopt_err_long must fail closed to Unknown: {:?}",
        setopt_summary.diagnostics
    );

    let getinfo_summary = analyze(body, "caller_getinfo_stub", &loaded);
    assert_eq!(
        getinfo_summary.status,
        AnalysisStatus::Unknown,
        "undeclared Wcurl_easy_getinfo_err_long must fail closed to Unknown: {:?}",
        getinfo_summary.diagnostics
    );
}

#[test]
fn curlwarning_static_empty_asm_stub_stays_unknown_without_w4_fallback() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    // Mirrors libcurl 8.18.0 `include/curl/typecheck-gcc.h:271-274` CURLWARNING.
    let body = r#"
static void __attribute__((__warning__("curl_easy_setopt expects a long argument")))
__attribute__((__unused__)) __attribute__((__noinline__))
Wcurl_easy_setopt_err_long(void)
{
    __asm__("");
}

int caller_curlwarning_body(void)
{
    void *h = alloc_handle(32);
    if (!h) {
        return 1;
    }
    Wcurl_easy_setopt_err_long();
    int rc = curl_easy_setopt_i32(h, 42, 1);
    release_handle(h);
    return rc;
}
"#;
    let summary = analyze(body, "caller_curlwarning_body", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "CURLWARNING static void {{ __asm__(\"\"); }} stub must not derive a W4 summary and must stay Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn typecheck_gcc_stmt_expr_wrappers_stay_unknown_in_admitted_and_unadmitted_positions() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    // Mirrors libcurl `typecheck-gcc.h` macro expansion using GCC statement
    // expression `({ ... })` guarded by `__builtin_constant_p(option)`.
    let body = r#"
static void __attribute__((__warning__("curl_easy_setopt expects a long argument")))
__attribute__((__unused__)) __attribute__((__noinline__))
_curl_easy_setopt_err_long(void)
{
    __asm__("");
}

#define curl_easy_setopt_checked(handle, option, value) __extension__({ \
    int _curl_opt = (option);                                           \
    if (__builtin_constant_p(_curl_opt)) {                              \
        if (_curl_opt == 999) {                                         \
            _curl_easy_setopt_err_long();                               \
        }                                                               \
    }                                                                   \
    curl_easy_setopt_i32((handle), _curl_opt, (value));                 \
})

int caller_admitted_pos(void)
{
    void *h = alloc_handle(32);
    if (!h) {
        return 1;
    }
    int rc = curl_easy_setopt_checked(h, 42, 1);
    release_handle(h);
    return rc;
}

int caller_unadmitted_pos(void)
{
    void *h = alloc_handle(32);
    if (!h) {
        return 1;
    }
    int failed = 0;
    if (curl_easy_setopt_checked(h, 42, 1) != 0) {
        failed = 1;
    }
    release_handle(h);
    return failed;
}
"#;
    let admitted = analyze(body, "caller_admitted_pos", &loaded);
    assert_eq!(
        admitted.status,
        AnalysisStatus::Unknown,
        "typecheck-gcc.h StmtExpr wrapper in initializer position must stay Unknown: {:?}",
        admitted.diagnostics
    );

    let unadmitted = analyze(body, "caller_unadmitted_pos", &loaded);
    assert_eq!(
        unadmitted.status,
        AnalysisStatus::Unknown,
        "typecheck-gcc.h StmtExpr wrapper in condition operand position must stay Unknown: {:?}",
        unadmitted.diagnostics
    );
}

#[test]
fn direct_contracted_curl_easy_setopt_certifies_safe_and_preserves_leak_detection() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let body = r#"
int caller_direct_safe(void)
{
    void *h = alloc_handle(32);
    if (!h) {
        return 1;
    }
    int rc = curl_easy_setopt_i32(h, 42, 1);
    release_handle(h);
    return rc;
}

int caller_direct_leak(void)
{
    void *h = alloc_handle(32);
    if (!h) {
        return 1;
    }
    int rc = curl_easy_setopt_i32(h, 42, 1);
    return rc;
}
"#;
    let safe_summary = analyze(body, "caller_direct_safe", &loaded);
    assert_eq!(
        safe_summary.status,
        AnalysisStatus::Safe,
        "direct contracted curl_easy_setopt with release_handle must certify Safe: {:?}",
        safe_summary.diagnostics
    );

    let leak_summary = analyze(body, "caller_direct_leak", &loaded);
    assert_eq!(
        leak_summary.status,
        AnalysisStatus::Unsafe,
        "direct contracted curl_easy_setopt without release_handle must detect Unsafe leak: {:?}",
        leak_summary.diagnostics
    );
    assert!(
        leak_summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic on caller_direct_leak, got: {:?}",
        leak_summary.diagnostics
    );
}
