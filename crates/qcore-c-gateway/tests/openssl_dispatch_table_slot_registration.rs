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

//! Card `OPENSSL-DISPATCH-TABLE-SLOT-REGISTRATION` (C04.19.3, gateway rule 12n):
//! `SSL_set_quic_tls_cbs(SSL *ssl, const OSSL_DISPATCH *cbs, void *arg)` passes
//! an `OSSL_DISPATCH` struct-array initializer whose entries carry OpenSSL QUIC
//! TLS callbacks (including `crypto_release_rcd`, invoked during `SSL_free`).
//!
//! Under `resource_contract_v1` (`C04.19.3`), `resource_callback_slot_registered`
//! requires a direct function-pointer (`fnptr`) parameter, so `SSL_set_quic_tls_cbs`
//! cannot be declared as a slot setter and dispatch-table slot registrations
//! without closed neutral callback evidence must fail closed (`Unknown`, never
//! `Safe`), while a closed neutral direct slot registration certifies `Safe`
//! (and rechecks via `check_legacy_safety_certificate` inside
//! `member_run_facts::scoped`):
//!
//! 1. **C04.19.3 loader boundary**: attempting to declare
//!    `resource_callback_slot_registered(ssl, ssl_st.quic_crypto_release_rcd, cbs)`
//!    where `cbs` is `ptr<const, u8>` (`const OSSL_DISPATCH *`) is rejected by
//!    the contract loader.
//! 2. **Dispatch-table initializer call (`SSL_set_quic_tls_cbs`) stays `Unknown`**:
//!    passing a constant `OSSL_DISPATCH` array initializer `{ { id, fn }, { 0, 0 } }`
//!    to undeclared `SSL_set_quic_tls_cbs` fails closed to `Unknown` (never `Safe`).
//! 3. **Unregistered opaque slot on `SSL_free` fails closed (`Unknown`)**:
//!    invoking `ssl_st.quic_crypto_release_rcd` on `SSL_free` when no declaration
//!    registers that slot fails closed (`no declaration registers the slot`).
//! 4. **Dispatch-table-indexed / casted callback opens the slot (`Unknown`)**:
//!    passing `(int (*)(SSL *, void *))cbs[0].function` to a declared direct slot
//!    setter opens the run's closure for the slot, so `SSL_free` stays `Unknown`.
//! 5. **Effectful and uncontracted slot candidates fail closed (`Unknown`)**:
//!    registering an effectful callback (releasing `arg`) or an uncontracted
//!    callback causes `SSL_free` to stay `Unknown` (never `Safe`).
//! 6. **Missing run facts fails closed (`Unknown`)**:
//!    invoking an opaque slot without `member_run_facts::scoped` fails closed to
//!    `Unknown`.
//! 7. **Positive control — closed neutral registration certifies `Safe`**:
//!    when a declared `fnptr` setter registers only a contracted neutral callback
//!    (`quic_release_ok`), `SSL_free` certifies `Safe` and independently rechecks
//!    via `check_legacy_safety_certificate` inside `member_run_facts::scoped`;
//!    omitting `q_free` on an independent local allocation is still caught as
//!    `Unsafe` (`Leak`).
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, `int` scalars,
//! `-> unit`, `ptr<mut, u8>`, no plain `long` at contract positions, no
//! `typedef enum`). Contracts are synthetic trusted test assumptions, not
//! library facts.

use std::collections::BTreeMap;
use std::sync::Arc;

use qcore_c_gateway::callback_member_closure::{MemberFacts, read_unit};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::member_run_facts::{DeclaredStore, RunMemberFacts, declarations_unit, scoped};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` for `size_t`, `int` for scalars,
// no plain `long` at contract positions, no `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef struct ssl_st SSL;
typedef struct ossl_dispatch_st {
    int function_id;
    void (*function)(void);
} OSSL_DISPATCH;

void *q_alloc(size_t n);
void q_free(void *p);

SSL *ssl_new(void);
int SSL_set_quic_tls_cbs(SSL *ssl, const OSSL_DISPATCH *cbs, void *arg);
int SSL_set_quic_crypto_release_cb(SSL *ssl, int (*cb)(SSL *s, void *arg), void *arg);
void ssl_free_registered(SSL *ssl);
void ssl_free_unregistered(SSL *ssl);

int quic_release_ok(SSL *s, void *arg);
int quic_release_effectful(SSL *s, void *arg);
int quic_release_uncontracted(SSL *s, void *arg);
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

extern fn ssl_new() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_owned(nullable);
};

extern fn SSL_set_quic_crypto_release_cb(ssl: ptr<mut, u8>, cb: fnptr, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ssl);
    ensures normal resource_borrowed(cb);
    ensures normal resource_borrowed(arg);
    ensures normal resource_callback_slot_registered(ssl, ssl_st.quic_crypto_release_rcd, cb);
    ensures normal resource_return_none();
};

extern fn ssl_free_registered(ssl: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ssl, nullable);
    ensures normal resource_callback_slot_invoked(ssl, ssl_st.quic_crypto_release_rcd, ssl, _);
    ensures normal resource_return_none();
};

extern fn ssl_free_unregistered(ssl: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(ssl, nullable);
    ensures normal resource_callback_slot_invoked(ssl, ssl_st.quic_unstated_release_rcd, ssl, _);
    ensures normal resource_return_none();
};

extern fn quic_release_ok(s: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(arg);
    ensures normal resource_return_none();
};

extern fn quic_release_effectful(s: ptr<mut, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(s);
    ensures normal resource_released(arg, nonnull);
    ensures normal resource_return_none();
};
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent OpenSSL dispatch-table slot test: {reason}");
            false
        }
    }
}

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "openssl_dispatch_table_slot_registration.qv".to_owned(),
        CONTRACTS_QV.to_owned(),
    )]))
    .expect("synthetic OpenSSL dispatch-table slot contracts load")
}

fn unit_facts(body: &str) -> MemberFacts {
    let source = format!("{BASE_C_DECLS}\n{body}");
    read_unit(
        &source,
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
    )
    .unwrap_or_else(|err| panic!("failed to read unit member facts: {err}\n{source}"))
}

fn declared_slot_stores() -> MemberFacts {
    declarations_unit(&[DeclaredStore::Parameter {
        member: "ssl_st.quic_crypto_release_rcd".to_owned(),
        function: "SSL_set_quic_crypto_release_cb".to_owned(),
        index: 1,
    }])
}

fn run_facts(units: Vec<MemberFacts>) -> Arc<RunMemberFacts> {
    Arc::new(RunMemberFacts::new(units, BTreeMap::new()))
}

fn analyze_entry(
    body: &str,
    entry: &str,
    run: Option<Arc<RunMemberFacts>>,
) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}\n{body}");
    let env = contracts();
    scoped(run, || {
        analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            entry,
            &env,
        )
    })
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

fn unsupported_descriptions(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|d| match &d.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn dispatch_table_param_slot_registration_rejected_by_loader() {
    let bad_qv = "\
module contract;

extern fn SSL_set_quic_tls_cbs(ssl: ptr<mut, u8>, cbs: ptr<const, u8>, arg: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(ssl);
    ensures normal resource_borrowed(cbs);
    ensures normal resource_borrowed(arg);
    ensures normal resource_callback_slot_registered(ssl, ssl_st.quic_crypto_release_rcd, cbs);
    ensures normal resource_return_none();
};
";
    let err = load_resource_contract_sources(&BTreeMap::from([(
        "bad_dispatch_slot.qv".to_owned(),
        bad_qv.to_owned(),
    )]))
    .expect_err("C04.19.3 must reject non-fnptr OSSL_DISPATCH parameter in slot registration");
    assert!(
        !err.is_empty(),
        "expected non-empty loader diagnostic for dispatch-table slot registration"
    );
}

#[test]
fn ssl_set_quic_tls_cbs_dispatch_table_initializer_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
static const OSSL_DISPATCH quic_cbs[] = {
    { 2005, (void (*)(void))quic_release_ok },
    { 0, (void (*)(void))0 }
};

int register_via_dispatch_table(void *arg) {
    SSL *ssl = ssl_new();
    if (ssl == (SSL *)0) {
        return -1;
    }
    int rc = SSL_set_quic_tls_cbs(ssl, quic_cbs, arg);
    ssl_free_registered(ssl);
    return rc;
}
";
    let run = run_facts(vec![declared_slot_stores(), unit_facts(body)]);
    let result = analyze_entry(body, "register_via_dispatch_table", Some(run));
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "undeclared SSL_set_quic_tls_cbs with OSSL_DISPATCH initializer must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "register_via_dispatch_table");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn unregistered_quic_release_slot_on_ssl_free_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
int free_with_unregistered_slot(void) {
    SSL *ssl = ssl_new();
    ssl_free_unregistered(ssl);
    return 0;
}
";
    let run = run_facts(vec![declared_slot_stores(), unit_facts(body)]);
    let result = analyze_entry(body, "free_with_unregistered_slot", Some(run));
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "invoking unregistered QUIC release slot on SSL_free must fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "free_with_unregistered_slot");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
    let leaves = unsupported_descriptions(&summary);
    assert!(
        leaves
            .iter()
            .any(|msg| msg.contains("no declaration registers the slot")),
        "expected unregistered-slot refusal diagnostic, got {leaves:?}"
    );
}

#[test]
fn dispatch_table_indexed_casted_slot_registration_opens_slot_unknown() {
    if !clang_available() {
        return;
    }
    let reg_unit = "\
static const OSSL_DISPATCH quic_cbs[] = {
    { 2005, (void (*)(void))quic_release_ok },
    { 0, (void (*)(void))0 }
};

int install_from_dispatch_entry(SSL *ssl, void *arg) {
    int (*cb)(SSL *, void *) = (int (*)(SSL *, void *))quic_cbs[0].function;
    return SSL_set_quic_crypto_release_cb(ssl, cb, arg);
}
";
    let caller_body = "\
int free_after_dispatch_extract(void) {
    SSL *ssl = ssl_new();
    ssl_free_registered(ssl);
    return 0;
}
";
    let run = run_facts(vec![
        declared_slot_stores(),
        unit_facts(reg_unit),
        unit_facts(caller_body),
    ]);
    let result = analyze_entry(caller_body, "free_after_dispatch_extract", Some(run));
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "dispatch-table indexed/casted callback registration must open slot and fail closed to Unknown, got {result:?}"
    );
    let summary = function_summary(&result, "free_after_dispatch_extract");
    assert_eq!(summary.status, AnalysisStatus::Unknown);
}

#[test]
fn effectful_and_uncontracted_slot_candidates_fail_closed_unknown() {
    if !clang_available() {
        return;
    }
    let caller_body = "\
int free_with_registered_slot(void) {
    SSL *ssl = ssl_new();
    ssl_free_registered(ssl);
    return 0;
}
";

    let effectful_reg = "\
int install_effectful(SSL *ssl, void *arg) {
    return SSL_set_quic_crypto_release_cb(ssl, quic_release_effectful, arg);
}
";
    let eff_run = run_facts(vec![
        declared_slot_stores(),
        unit_facts(effectful_reg),
        unit_facts(caller_body),
    ]);
    let eff_res = analyze_entry(caller_body, "free_with_registered_slot", Some(eff_run));
    assert!(
        matches!(eff_res, UnrestrictedLegacyResult::Unknown { .. }),
        "effectful callback candidate must fail closed to Unknown, got {eff_res:?}"
    );
    assert_eq!(
        function_summary(&eff_res, "free_with_registered_slot").status,
        AnalysisStatus::Unknown
    );

    let uncontracted_reg = "\
int install_uncontracted(SSL *ssl, void *arg) {
    return SSL_set_quic_crypto_release_cb(ssl, quic_release_uncontracted, arg);
}
";
    let unc_run = run_facts(vec![
        declared_slot_stores(),
        unit_facts(uncontracted_reg),
        unit_facts(caller_body),
    ]);
    let unc_res = analyze_entry(caller_body, "free_with_registered_slot", Some(unc_run));
    assert!(
        matches!(unc_res, UnrestrictedLegacyResult::Unknown { .. }),
        "uncontracted callback candidate must fail closed to Unknown, got {unc_res:?}"
    );
    assert_eq!(
        function_summary(&unc_res, "free_with_registered_slot").status,
        AnalysisStatus::Unknown
    );
}

#[test]
fn slot_invocation_without_run_facts_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let body = "\
int free_without_run_facts(void) {
    SSL *ssl = ssl_new();
    ssl_free_registered(ssl);
    return 0;
}
";
    let result = analyze_entry(body, "free_without_run_facts", None);
    assert!(
        matches!(result, UnrestrictedLegacyResult::Unknown { .. }),
        "opaque slot invocation without installed RunMemberFacts must fail closed to Unknown, got {result:?}"
    );
    assert_eq!(
        function_summary(&result, "free_without_run_facts").status,
        AnalysisStatus::Unknown
    );
}

#[test]
fn closed_neutral_slot_registration_certifies_safe_and_rechecks() {
    if !clang_available() {
        return;
    }
    let body = "\
int register_and_free_neutral(void *arg) {
    void *buf = q_alloc(32);
    if (buf == (void *)0) {
        return -1;
    }
    SSL *ssl = ssl_new();
    if (ssl == (SSL *)0) {
        q_free(buf);
        return -1;
    }
    int rc = SSL_set_quic_crypto_release_cb(ssl, quic_release_ok, arg);
    ssl_free_registered(ssl);
    q_free(buf);
    return rc;
}
";
    let run = run_facts(vec![declared_slot_stores(), unit_facts(body)]);
    let result = analyze_entry(body, "register_and_free_neutral", Some(Arc::clone(&run)));
    let UnrestrictedLegacyResult::Safe(cert) = result else {
        panic!("closed neutral slot registration must certify Safe, got {result:?}");
    };
    scoped(Some(Arc::clone(&run)), || {
        check_legacy_safety_certificate(&cert)
    })
    .expect("closed neutral slot registration certificate independently rechecks");

    // Custody preservation: omitting `q_free(buf)` is still caught as Unsafe (Leak).
    let leak_body = "\
int register_and_leak_buf(void *arg) {
    void *buf = q_alloc(32);
    if (buf == (void *)0) {
        return -1;
    }
    SSL *ssl = ssl_new();
    if (ssl == (SSL *)0) {
        q_free(buf);
        return -1;
    }
    int rc = SSL_set_quic_crypto_release_cb(ssl, quic_release_ok, arg);
    ssl_free_registered(ssl);
    (void)buf;
    return rc;
}
";
    let leak_run = run_facts(vec![declared_slot_stores(), unit_facts(leak_body)]);
    let leak_res = analyze_entry(leak_body, "register_and_leak_buf", Some(leak_run));
    let leak_summary = function_summary(&leak_res, "register_and_leak_buf");
    assert_eq!(
        leak_summary.status,
        AnalysisStatus::Unsafe,
        "omitting q_free(buf) alongside closed neutral slot must be Unsafe: {:?}",
        leak_summary.diagnostics
    );
    assert!(
        leak_summary
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic, got {:?}",
        leak_summary.diagnostics
    );
}
