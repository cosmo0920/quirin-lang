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

//! End-to-end Winsock2 LLP64 (`x86_64-pc-windows-msvc`) custody test:
//! verifies that `libc/socket.qv` (POSIX) and `libc/win32/winsock2.qv`
//! (`[[quant #platform Windows]]`) coexist in one environment, resolve cleanly
//! per target triple, recognize `INVALID_SOCKET` (`(SOCKET)(~0)`), certify
//! balanced `socket`/`send`/`closesocket` flows as `Safe`, and accuse leaks,
//! double closes, and use-after-`closesocket`.

use std::collections::BTreeMap;

use qcore_c_gateway::c_frontend_identity::CTargetTriple;
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, CCompilerDialect, CFrontendFlag, CPreprocessorOption,
    LegacyDiagnosticKind, LegacyFunctionScope, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::{check_source_assumptions, load_resource_contract_sources};
use qcore_schemas::contract::DeclarationKey;
use qcore_schemas::contract_revision::PinMismatchReason;

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

const POSIX_SOCKET_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/socket.qv");
const POSIX_UNISTD_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/unistd.qv");
const WINSOCK2_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/win32/winsock2.qv");
const WIN32_HANDLES_QV: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/win32/win32_handles.qv");

const WINSOCK_SOURCE: &str = "
typedef char CHAR;
typedef const CHAR *LPCSTR, *PCSTR;
typedef const CHAR *LPCCH, *PCCH;
typedef unsigned short WCHAR;
typedef WCHAR *NWPSTR, *LPWSTR, *PWSTR;
typedef void *PVOID;
typedef void *HANDLE;
typedef int INT;
typedef int BOOL;
typedef unsigned int UINT;
typedef unsigned long DWORD; // llp64-scan: allow (explicit LLP64 --target=x86_64-pc-windows-msvc)
typedef __declspec(dllimport) BOOL (__stdcall *PFN_CERT_IS_WEAK_HASH)(DWORD dwFlags);
typedef DWORD (__stdcall PM_CLOSE_PROC)(void);
typedef unsigned __int64 UINT_PTR, *PUINT_PTR; // llp64-scan: allow (explicit LLP64 --target=x86_64-pc-windows-msvc)
typedef UINT_PTR (__stdcall *LPOFNHOOKPROC)(int);
typedef UINT_PTR SOCKET;
typedef struct addrinfo { int ai_flags; } ADDRINFOA, *PADDRINFOA;
#define INVALID_SOCKET (SOCKET)(~0)

__declspec(dllimport) SOCKET __stdcall socket(int af, int type, int protocol);
__declspec(dllimport) int __stdcall send(SOCKET s, const char *buf, int len, int flags);
__declspec(dllimport) int __stdcall closesocket(SOCKET s);
__declspec(dllimport) int __stdcall WSAGetLastError(void);
__declspec(dllimport) INT __stdcall getaddrinfo(PCSTR node, PCSTR service, const ADDRINFOA *hints, PADDRINFOA *res);
__declspec(dllimport) void __stdcall freeaddrinfo(PADDRINFOA res);
__declspec(dllimport) INT __stdcall inet_pton(INT family, PCSTR src, PVOID dst);
__declspec(dllimport) BOOL __stdcall CloseHandle(HANDLE hObject);
__declspec(dllimport) DWORD __stdcall GetLastError(void);
__declspec(dllimport) int __stdcall MultiByteToWideChar(UINT CodePage, DWORD dwFlags, LPCCH lpMultiByteStr, int cbMultiByte, LPWSTR lpWideCharStr, int cchWideChar);

int balanced_winsock(const char *buf) {
    SOCKET s = socket(2, 1, 0);
    if (s == INVALID_SOCKET) {
        return -1;
    }
    send(s, buf, 4, 0);
    closesocket(s);
    return 0;
}

int leaked_winsock(const char *buf) {
    SOCKET s = socket(2, 1, 0);
    if (s == INVALID_SOCKET) {
        return -1;
    }
    send(s, buf, 4, 0);
    return 0;
}

int use_after_closesocket(const char *buf) {
    SOCKET s = socket(2, 1, 0);
    if (s == INVALID_SOCKET) {
        return -1;
    }
    closesocket(s);
    send(s, buf, 4, 0);
    return 0;
}

int double_closesocket(void) {
    SOCKET s = socket(2, 1, 0);
    if (s == INVALID_SOCKET) {
        return -1;
    }
    closesocket(s);
    closesocket(s);
    return 0;
}

int wsa_error_check(void) {
    int err = WSAGetLastError();
    if (err == 0) {
        return 0;
    }
    return -1;
}

int balanced_getaddrinfo(PCSTR host, PVOID out_ip) {
    PADDRINFOA res = 0;
    if (inet_pton(2, host, out_ip) <= 0) {
        return -1;
    }
    if (getaddrinfo(host, 0, 0, &res) != 0) {
        return -1;
    }
    freeaddrinfo(res);
    return 0;
}

int win32_handle_and_error_check(LPCCH src, LPWSTR dst, HANDLE h) {
    DWORD err = GetLastError();
    int n = MultiByteToWideChar(65001, 0, src, -1, dst, 16);
    if (err != 0 || n == 0) {
        return -1;
    }
    if (h != 0) {
        CloseHandle(h);
    }
    return 0;
}
";

const POSIX_SOURCE: &str = "
typedef __SIZE_TYPE__ size_t;
typedef __PTRDIFF_TYPE__ ssize_t;

int socket(int domain, int type, int protocol);
ssize_t send(int fd, const void *buf, size_t len, int flags);
int close(int fd);

int balanced_posix(const char *buf) {
    int fd = socket(2, 1, 0);
    if (fd < 0) {
        return -1;
    }
    send(fd, buf, 4, 0);
    close(fd);
    return 0;
}
";

fn combined_contracts() -> qcore_c_gateway::legacy_c::ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        ("libc/socket.qv".to_owned(), POSIX_SOCKET_QV.to_owned()),
        ("libc/unistd.qv".to_owned(), POSIX_UNISTD_QV.to_owned()),
        ("libc/win32/winsock2.qv".to_owned(), WINSOCK2_QV.to_owned()),
        (
            "libc/win32/win32_handles.qv".to_owned(),
            WIN32_HANDLES_QV.to_owned(),
        ),
    ]))
    .expect("POSIX + Winsock2 + Win32 handles contracts load together without duplicate collision")
}

fn clang_available() -> bool {
    qcore_c_gateway::clang_command().is_ok()
}

fn target_options(triple: &str) -> Vec<CPreprocessorOption> {
    vec![CPreprocessorOption::FrontendFlag(CFrontendFlag::Target(
        CTargetTriple::parse(triple).expect("valid target triple"),
    ))]
}

#[test]
fn winsock2_custody_certifies_balanced_and_accuses_glitches() {
    if !clang_available() {
        return;
    }
    let contracts = combined_contracts();
    let unit = C11TranslationUnit {
        source: WINSOCK_SOURCE,
        dialect: CCompilerDialect::C17,
        preprocessor_options: target_options("x86_64-pc-windows-msvc"),
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, "balanced_winsock", &contracts)
        .expect("Winsock2 unit analyses under LLP64");
    let summary = match &result {
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary,
        other => panic!("no per-function summary: {other:?}"),
    };

    assert_eq!(
        summary.functions["balanced_winsock"].status,
        AnalysisStatus::Safe,
        "balanced_winsock must be Safe: {:?}",
        summary.functions["balanced_winsock"]
    );
    assert_eq!(
        summary.functions["wsa_error_check"].status,
        AnalysisStatus::Safe,
        "wsa_error_check must be Safe: {:?}",
        summary.functions["wsa_error_check"]
    );
    assert_eq!(
        summary.functions["balanced_getaddrinfo"].status,
        AnalysisStatus::Safe,
        "balanced_getaddrinfo must be Safe: {:?}",
        summary.functions["balanced_getaddrinfo"]
    );
    assert_eq!(
        summary.functions["win32_handle_and_error_check"].status,
        AnalysisStatus::Safe,
        "win32_handle_and_error_check must be Safe: {:?}",
        summary.functions["win32_handle_and_error_check"]
    );

    assert_eq!(
        summary.functions["leaked_winsock"].status,
        AnalysisStatus::Unsafe,
        "leaked_winsock must be Unsafe: {:?}",
        summary.functions["leaked_winsock"]
    );
    assert!(
        summary.functions["leaked_winsock"]
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "leaked_winsock must report Leak: {:?}",
        summary.functions["leaked_winsock"].diagnostics
    );

    assert_eq!(
        summary.functions["use_after_closesocket"].status,
        AnalysisStatus::Unsafe,
        "use_after_closesocket must be Unsafe: {:?}",
        summary.functions["use_after_closesocket"]
    );
    assert!(
        summary.functions["use_after_closesocket"]
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::UseAfterClose { .. })),
        "use_after_closesocket must report UseAfterClose: {:?}",
        summary.functions["use_after_closesocket"].diagnostics
    );

    assert_eq!(
        summary.functions["double_closesocket"].status,
        AnalysisStatus::Unsafe,
        "double_closesocket must be Unsafe: {:?}",
        summary.functions["double_closesocket"]
    );
    assert!(
        summary.functions["double_closesocket"]
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::DoubleRelease { .. })),
        "double_closesocket must report DoubleRelease: {:?}",
        summary.functions["double_closesocket"].diagnostics
    );
}

/// A unit that is Safe as a whole is issued a certificate over the contracts
/// specialised to its target, and that certificate replays: the reload of the
/// declared sources is specialised to the same target.
#[test]
fn a_wholly_safe_windows_unit_is_certified() {
    if !clang_available() {
        return;
    }
    let contracts = combined_contracts();
    // Plain declarations: a unit certificate needs every file-scope construct
    // enumerated, which `__declspec` prototypes are not.
    let unit = C11TranslationUnit {
        source: "typedef unsigned __int64 SOCKET;\n\
                 SOCKET socket(int af, int type, int protocol);\n\
                 int closesocket(SOCKET s);\n\
                 int balanced_winsock(void) {\n    SOCKET s = socket(2, 1, 0);\n    \
                 if (s == (SOCKET)(~0)) {\n        return -1;\n    }\n    \
                 closesocket(s);\n    return 0;\n}\n",
        dialect: CCompilerDialect::C17,
        preprocessor_options: target_options("x86_64-pc-windows-msvc"),
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, "balanced_winsock", &contracts).unwrap();
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("the balanced unit must be Safe: {result:?}");
    };
    check_legacy_safety_certificate(&certificate).unwrap();
    // The same certificate does not replay as another target's.
    let mut other = certificate.clone();
    other.contracts = contracts.specialize_for_target("x86_64-pc-linux-gnu");
    assert!(check_legacy_safety_certificate(&other).is_err());
}

/// Each declaration of a name stands by its own pin (card
/// CONTRACT-PIN-PER-PLATFORM). A name withheld for its default declaration's
/// pin used to stay withheld under every target: safe, but it held the
/// reviewed override too, and it hid that the override's pin admitted the
/// default. Now a withheld default is withheld where it applies and a withheld
/// override where that applies; the specialised environments still replay
/// against their declared sources, and specialising twice changes nothing.
#[test]
fn a_withheld_declaration_is_withheld_where_it_applies() {
    let declaration = |scope: &str, ty: &str| {
        format!(
            "module contract;\n{scope}extern fn h_close(h: {ty}) -> i32\ncontract {{\n    \
             requires resource_contract_v1;\n    ensures normal resource_borrowed(h);\n    \
             ensures normal resource_return_none();\n}};\n\
             {scope}extern fn h_poll(h: {ty}) -> i32\ncontract {{\n    \
             requires resource_contract_v1;\n    ensures normal resource_borrowed(h);\n    \
             ensures normal resource_return_none();\n}};\n"
        )
    };
    let released = declaration("[[quant #platform Windows]]\n", "isize").replacen(
        "resource_borrowed(h);",
        "resource_released(h, valid);\n    ensures normal resource_kind(h, descriptor);",
        1,
    );
    let loaded = load_resource_contract_sources(&BTreeMap::from([
        ("fixture/close.qv".to_owned(), declaration("", "i32")),
        ("fixture/win32/close.qv".to_owned(), released),
    ]))
    .unwrap();
    let default = loaded.functions()["h_close"].clone();
    let scoped = &loaded.platform_functions()["h_close"][0];
    let overriding = scoped.contract.clone();
    let key = DeclarationKey::new("h_close", &scoped.scope);
    for (default_held, override_held) in
        [(false, false), (true, false), (false, true), (true, true)]
    {
        let mut contracts = loaded.clone();
        if default_held {
            contracts
                .withhold_for_pin_mismatch(
                    "h_close",
                    "fixture/close.qv".into(),
                    PinMismatchReason::SourceChanged,
                    None,
                    "fixture".into(),
                )
                .unwrap();
        }
        if override_held {
            contracts
                .withhold_platform_for_pin_mismatch(
                    &key,
                    "fixture/win32/close.qv".into(),
                    PinMismatchReason::NotInLock,
                    None,
                    "fixture".into(),
                )
                .unwrap();
        }
        for (triple, contract, held) in [
            ("x86_64-pc-windows-msvc", &overriding, override_held),
            ("x86_64-pc-linux-gnu", &default, default_held),
        ] {
            let target = contracts.specialize_for_target(triple);
            let withheld = target.pin_mismatch().get("h_close");
            let applied = target.functions().get("h_close");
            assert_eq!(
                (applied, withheld.map(|withheld| &withheld.contract)),
                if held {
                    (None, Some(contract))
                } else {
                    (Some(contract), None)
                },
                "{triple} {default_held} {override_held}"
            );
            // The name not withheld is specialised as before.
            assert!(target.functions().contains_key("h_poll"), "{triple}");
            check_source_assumptions(&target).unwrap();
            assert_eq!(target.specialize_for_target(triple), target);
        }
    }
    // A name no table holds (withdrawn for another reason) stays out.
    let mut withdrawn = loaded.clone();
    withdrawn.withdraw_declaration("h_close");
    let target = withdrawn.specialize_for_target("x86_64-pc-windows-msvc");
    assert!(!target.functions().contains_key("h_close"));
    assert!(!target.pin_mismatch().contains_key("h_close"));
}

#[test]
fn posix_socket_stays_intact_on_linux_when_winsock2_is_loaded() {
    if !clang_available() {
        return;
    }
    let contracts = combined_contracts();
    let unit = C11TranslationUnit {
        source: POSIX_SOURCE,
        dialect: CCompilerDialect::C17,
        preprocessor_options: target_options("x86_64-pc-linux-gnu"),
        function_scope: LegacyFunctionScope::MainSourceDefinitions,
        ..Default::default()
    };
    let result = analyze_unrestricted_c11(&unit, "balanced_posix", &contracts)
        .expect("POSIX unit analyses under LP64");
    let UnrestrictedLegacyResult::Safe(certificate) = result else {
        panic!("balanced_posix must be Safe on LP64 Linux: {result:?}");
    };
    assert_eq!(
        certificate.summary.functions["balanced_posix"].status,
        AnalysisStatus::Safe
    );
}

/// Every function of both units, under the target each is written for (user
/// decision 3: a new gateway integration test ships a verdict lock).
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(clang_available()) {
        return;
    }
    let contracts = combined_contracts();
    let sha = verdict_lock::canonical_contracts_sha256(&[
        ("libc/socket.qv", POSIX_SOCKET_QV),
        ("libc/unistd.qv", POSIX_UNISTD_QV),
        ("libc/win32/winsock2.qv", WINSOCK2_QV),
        ("libc/win32/win32_handles.qv", WIN32_HANDLES_QV),
    ]);
    let mut session = verdict_lock::VerdictLockSession::new("winsock2_custody");
    for (source, triple, entry) in [
        (WINSOCK_SOURCE, "x86_64-pc-windows-msvc", "balanced_winsock"),
        (POSIX_SOURCE, "x86_64-pc-linux-gnu", "balanced_posix"),
    ] {
        let unit = C11TranslationUnit {
            source,
            dialect: CCompilerDialect::C17,
            preprocessor_options: target_options(triple),
            function_scope: LegacyFunctionScope::MainSourceDefinitions,
            ..Default::default()
        };
        let result = analyze_unrestricted_c11(&unit, entry, &contracts).expect("the unit analyses");
        let summary = match &result {
            UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
            UnrestrictedLegacyResult::Unsafe(summary) => summary,
            UnrestrictedLegacyResult::Unknown {
                partial: Some(summary),
                ..
            } => summary,
            other => panic!("no per-function summary: {other:?}"),
        };
        for (name, function) in &summary.functions {
            session.record(
                name,
                name,
                "libc/socket+unistd+win32/winsock2+win32_handles",
                &sha,
                source,
                match function.status {
                    AnalysisStatus::Safe => "Safe",
                    AnalysisStatus::Pending => "Pending",
                    AnalysisStatus::Unknown => "Unknown",
                    AnalysisStatus::Unsafe => "Unsafe",
                },
                function
                    .diagnostics
                    .iter()
                    .map(|diagnostic| format!("{:?}", diagnostic.kind))
                    .collect(),
            );
        }
    }
    session.verify_or_emit(include_str!("locks/winsock2_custody.verdicts.lock"));
}
