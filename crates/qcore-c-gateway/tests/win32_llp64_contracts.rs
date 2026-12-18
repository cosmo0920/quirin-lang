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

//! End-to-end LLP64 (`x86_64-pc-windows-msvc`) + Win32 contract test:
//! verifies that Win32 `DWORD` (`unsigned long` = `u32` on LLP64) and
//! `in_winevtlog` contracts agree on ABI, certify balanced handle/heap custody
//! as `Safe`, accuse leaked allocations, and withdraw width mismatches.

use std::collections::BTreeMap;

use qcore_c_gateway::c_frontend_identity::CTargetTriple;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, CFrontendFlag, CPreprocessorOption,
    LegacyDiagnosticKind, LegacyFunctionScope, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const WIN32_HANDLES_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/win32/win32_handles.qv");
const IN_WINEVTLOG_QV: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/plugins/win32/in_winevtlog.qv"
);

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

fn llp64_options() -> Vec<CPreprocessorOption> {
    vec![CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(
        CTargetTriple::parse("x86_64-pc-windows-msvc").expect("valid LLP64 triple"),
    ))]
}

#[test]
fn win32_heap_and_winevtlog_contracts_certify_under_llp64() {
    if !clang_available() {
        return;
    }
    let contracts = load_resource_contract_sources(&BTreeMap::from([
        ("win32_handles.qv".to_owned(), WIN32_HANDLES_QV.to_owned()),
        ("in_winevtlog.qv".to_owned(), IN_WINEVTLOG_QV.to_owned()),
    ]))
    .expect("Win32 contracts load");

    // LLP64 Win32 typedefs: DWORD is 32-bit unsigned long, SIZE_T is __SIZE_TYPE__.
    let source = "
typedef unsigned long DWORD; // llp64-scan: allow (explicit LLP64 --target=x86_64-pc-windows-msvc)
typedef int BOOL;
typedef void *HANDLE;
typedef __SIZE_TYPE__ SIZE_T;

void *HeapAlloc(HANDLE hHeap, DWORD dwFlags, SIZE_T dwBytes);
BOOL HeapFree(HANDLE hHeap, DWORD dwFlags, void *lpMem);
DWORD WaitForSingleObject(HANDLE hHandle, DWORD dwMilliseconds);

struct winevtlog_channel;
struct winevtlog_config;
struct winevtlog_channel *winevtlog_open(const char *channel);
void winevtlog_close(struct winevtlog_channel *ch);
int winevtlog_read(struct winevtlog_channel *ch, struct winevtlog_config *ctx, unsigned int *read);

int balanced_heap(HANDLE heap, HANDLE ev) {
    void *buf = HeapAlloc(heap, 0, 64);
    if (buf == 0) {
        return -1;
    }
    WaitForSingleObject(ev, 100);
    HeapFree(heap, 0, buf);
    return 0;
}

int leaked_heap(HANDLE heap) {
    void *buf = HeapAlloc(heap, 0, 64);
    if (buf == 0) {
        return -1;
    }
    return 0;
}

int balanced_winevtlog(const char *name, struct winevtlog_config *ctx, unsigned int *count) {
    struct winevtlog_channel *ch = winevtlog_open(name);
    if (ch == 0) {
        return -1;
    }
    winevtlog_read(ch, ctx, count);
    winevtlog_close(ch);
    return 0;
}
";
    let unit = C11TranslationUnit {
        source,
        dialect: CCompilerDialect::C17,
        preprocessor_options: llp64_options(),
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };

    let result = analyze_unrestricted_c11(&unit, "balanced_heap", &contracts)
        .expect("unit analyses under LLP64");
    let UnrestrictedLegacyResult::Unsafe(summary) = result else {
        panic!("unit join with leaked_heap must be Unsafe: {result:?}");
    };
    assert_eq!(
        summary.functions["balanced_heap"].status,
        AnalysisStatus::Safe,
        "balanced_heap must be Safe under LLP64"
    );
    assert_eq!(
        summary.functions["balanced_winevtlog"].status,
        AnalysisStatus::Safe,
        "balanced_winevtlog must be Safe under LLP64"
    );
    assert_eq!(
        summary.functions["leaked_heap"].status,
        AnalysisStatus::Unsafe,
        "leaked_heap must be provisional Unsafe"
    );
}

#[test]
fn lp64_u64_contract_against_llp64_dword_is_withdrawn() {
    if !clang_available() {
        return;
    }
    let bad_contract = "module contract;
[[quant #platform Windows]]
extern fn SetLastError(dwErrCode: u64) -> unit
contract {
    requires resource_contract_v1;
    requires resource_revision(flexible);
    ensures normal resource_borrowed(dwErrCode);
    ensures normal resource_return_none();
};
";
    let contracts = load_resource_contract_sources(&BTreeMap::from([(
        "bad_win32.qv".to_owned(),
        bad_contract.to_owned(),
    )]))
    .expect("bad contract loads");

    let source = "
typedef unsigned long DWORD; // llp64-scan: allow (explicit LLP64 --target=x86_64-pc-windows-msvc)
void SetLastError(DWORD dwErrCode);
void caller(void) { SetLastError(5); }
";
    let unit = C11TranslationUnit {
        source,
        dialect: CCompilerDialect::C17,
        preprocessor_options: llp64_options(),
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, "caller", &contracts).expect("analyses");
    let UnrestrictedLegacyResult::Unknown {
        partial: Some(summary),
        ..
    } = result
    else {
        panic!("u64 against LLP64 DWORD (unsigned long = u32) must withdraw: {result:?}");
    };
    let func = &summary.functions["caller"];
    assert_eq!(func.status, AnalysisStatus::Unknown);
    assert!(
        func.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("abi-parameter-type-disagreement")
        )),
        "{:?}",
        func.diagnostics
    );
}
