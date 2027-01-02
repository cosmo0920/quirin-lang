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

//! Card `W46-FLUENT-TLS-RETAINED-RESULT`:
//! Raw output-thread TLS getters returning retained storage (such as
//! `flb_output_thread_instance_get`, reading `FLB_TLS_GET(local_thread_instance)`)
//! must enforce fail-closed retained-result custody:
//!
//! 1. **Borrowed read under explicit retained/non-owned contract (`Safe`)**:
//!    calling a contracted `resource_return_none()` TLS getter and performing
//!    a null check and borrowed-only read certifies `Safe` and passes
//!    `check_legacy_safety_certificate`.
//! 2. **Releasing TLS-returned pointer fails closed (non-`Safe`)**:
//!    passing the pointer returned by the TLS getter to `q_free`
//!    (`resource_released(p, nonnull)`) refuses and never certifies `Safe`.
//! 3. **Undeclared TLS getter fails closed (`Unknown`)**:
//!    calling an undeclared TLS getter fails closed to `Unknown`.
//! 4. **Balanced local allocation alongside TLS getter (`Safe`) + leak control (`Unsafe`)**:
//!    allocating a local buffer via `q_alloc` (`resource_return_owned(nullable)`),
//!    reading the TLS getter as a borrowed pointer, and releasing the local
//!    buffer certifies `Safe`; omitting `q_free` on the local buffer is caught
//!    as `Unsafe` (the TLS getter does not discharge or mask caller custody).
//! 5. **C11 `_Thread_local` getter body (rule 54)**:
//!    a custody-free whole read of `_Thread_local void *local_thread_instance`
//!    returned through an automatic local certifies `Safe`, while attempting to
//!    release that copy withholds rule 54 and fails closed (non-`Safe`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! no plain `long` at contract positions, no `typedef enum`, `.qv` contract
//! extension). Contracts are synthetic trusted test assumptions, not library
//! facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` for scalars,
// no plain `long` at contract positions, no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
void *flb_output_thread_instance_get(void);
void *flb_output_thread_instance_get_undeclared(void);
int flb_output_instance_touch(void *ins);
";

const CONTRACTS_QV: &str = "\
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
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};

extern fn flb_output_thread_instance_get() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};

extern fn flb_output_instance_touch(ins: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ins);
    ensures normal resource_return_none();
};
";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "w46_fluent_tls_retained_result.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic W46 TLS retained-result contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W46 TLS retained-result test: {reason}");
            false
        }
    }
}

fn analyze_entry(body: &str, entry: &str) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts();
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        &env,
    )
    .expect("fixture compiles")
}

fn function_summary(result: &UnrestrictedLegacyResult, entry: &str) -> LegacyFunctionSummary {
    let program = match result {
        UnrestrictedLegacyResult::Safe(cert) => &cert.summary,
        UnrestrictedLegacyResult::Unsafe(program)
        | UnrestrictedLegacyResult::Unknown {
            partial: Some(program),
            ..
        } => program,
        other => panic!("no program summary for `{entry}`: {other:?}"),
    };
    program.functions[entry].clone()
}

#[test]
fn tls_getter_borrowed_read_certifies_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
int read_tls_instance(void) {
    void *ins = flb_output_thread_instance_get();
    if (!ins) {
        return -1;
    }
    return flb_output_instance_touch(ins);
}
";
    let result = analyze_entry(body, "read_tls_instance");
    match &result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["read_tls_instance"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!("expected Safe for borrowed read of contracted TLS getter, got {other:?}"),
    }
}

#[test]
fn releasing_tls_getter_result_fails_closed_non_safe() {
    if !clang_available() {
        return;
    }
    let body = "\
int free_tls_instance(void) {
    void *ins = flb_output_thread_instance_get();
    if (ins) {
        q_free(ins);
    }
    return 0;
}
";
    let result = analyze_entry(body, "free_tls_instance");
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "releasing a TLS retained-storage result must fail closed (non-Safe), got {result:?}"
    );
    let summary = function_summary(&result, "free_tls_instance");
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "free_tls_instance must not certify Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn undeclared_tls_getter_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
int read_undeclared_tls_instance(void) {
    void *ins = flb_output_thread_instance_get_undeclared();
    if (!ins) {
        return -1;
    }
    return 0;
}
";
    let result = analyze_entry(body, "read_undeclared_tls_instance");
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "undeclared TLS getter must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "read_undeclared_tls_instance");
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "undeclared TLS getter summary must be Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn balanced_local_allocation_alongside_tls_getter_certifies_safe_and_leak_is_unsafe() {
    if !clang_available() {
        return;
    }
    let balanced_body = "\
int work_with_local_alloc_and_tls(size_t n) {
    void *buf = q_alloc(n);
    if (!buf) {
        return -1;
    }
    void *ins = flb_output_thread_instance_get();
    int rc = 0;
    if (ins) {
        rc = flb_output_instance_touch(ins);
    }
    q_free(buf);
    return rc;
}
";
    let balanced_result = analyze_entry(balanced_body, "work_with_local_alloc_and_tls");
    match &balanced_result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["work_with_local_alloc_and_tls"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => {
            panic!("expected Safe for balanced local allocation alongside TLS getter, got {other:?}")
        }
    }

    // Omitting `q_free(buf)` must still be caught as Unsafe: the TLS getter
    // neither discharges nor masks caller ownership obligations.
    let leak_body = "\
int leak_local_alloc_with_tls(size_t n) {
    void *buf = q_alloc(n);
    if (!buf) {
        return -1;
    }
    void *ins = flb_output_thread_instance_get();
    int rc = 0;
    if (ins) {
        rc = flb_output_instance_touch(ins);
    }
    return rc;
}
";
    let leak_result = analyze_entry(leak_body, "leak_local_alloc_with_tls");
    let leak_summary = function_summary(&leak_result, "leak_local_alloc_with_tls");
    assert_eq!(
        leak_summary.status,
        AnalysisStatus::Unsafe,
        "contracted TLS getter must preserve caller leak obligations: {:?}",
        leak_summary.diagnostics
    );
}

#[test]
fn c11_thread_local_getter_body_rule54_custody_free_and_withheld_controls() {
    if !clang_available() {
        return;
    }
    let getter_body = "\
static _Thread_local void *local_thread_instance;
void *tls_raw_getter_body(void) {
    void *th_ins = local_thread_instance;
    return th_ins;
}
";
    let getter_result = analyze_entry(getter_body, "tls_raw_getter_body");
    match &getter_result {
        UnrestrictedLegacyResult::Safe(cert) => {
            assert_eq!(
                cert.summary.functions["tls_raw_getter_body"].status,
                AnalysisStatus::Safe
            );
            check_legacy_safety_certificate(cert).expect("certificate rechecks");
        }
        other => panic!("expected Safe for rule-54 C11 _Thread_local getter body, got {other:?}"),
    }

    let release_body = "\
static _Thread_local void *local_thread_instance;
int tls_raw_getter_releases_copy(void) {
    void *th_ins = local_thread_instance;
    if (th_ins) {
        q_free(th_ins);
    }
    return 0;
}
";
    let release_result = analyze_entry(release_body, "tls_raw_getter_releases_copy");
    assert!(
        !matches!(release_result, UnrestrictedLegacyResult::Safe(_)),
        "releasing a _Thread_local copy must withhold rule 54 and fail closed, got {release_result:?}"
    );
    let release_summary = function_summary(&release_result, "tls_raw_getter_releases_copy");
    assert_ne!(
        release_summary.status,
        AnalysisStatus::Safe,
        "releasing a _Thread_local copy must not certify Safe: {:?}",
        release_summary.diagnostics
    );
}
