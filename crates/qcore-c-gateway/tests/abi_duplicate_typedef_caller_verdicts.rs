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

//! Card `ABI-DUPLICATE-TYPEDEF-CALLER-VERDICTS` (Batch 89):
//! verifies end-to-end caller verdicts for `rd_kafka_error_new_v`-shaped
//! callees (`code: i32`, `fmt: ptr<const, u8>`, `ap: va_list` -> owned
//! nullable `ptr<mut, u8>`) under duplicate `va_list` typedef agreement and
//! fail-closed withdrawal:
//!
//! * **Agreed duplicate `va_list` typedef + balanced caller → `Safe`:**
//!   the glibc + Clang duplicate `va_list` typedef triple composes cleanly,
//!   `declared_abi_census` reports `AbiOutcome::Agreed`, and a caller that
//!   pairs `__builtin_va_start`/`__builtin_va_end` and releases the non-null
//!   owned result certifies `Safe` (with independent certificate recheck).
//! * **Agreed duplicate `va_list` typedef + leaking caller → `Unsafe`:**
//!   a caller that drops the owned nullable result without releasing it is
//!   caught as `Unsafe` with a `Leak` diagnostic.
//! * **Agreed duplicate `va_list` typedef + unbalanced `va_end` → `Unknown`:**
//!   forgetting `__builtin_va_end` stays fail-closed `Unknown`.
//! * **Disagreeing duplicate typedef (block-scope shadowing) → `Unknown`:**
//!   a block-scope `typedef int k_va_t;` shadowing file-scope
//!   `typedef __builtin_va_list k_va_t;` withdraws the contract with
//!   `AbiRefusal::UnreadableDeclaration` and forces the caller to `Unknown`.
//! * **Unread-shape shadowing typedef → `Unknown`:**
//!   a block-scope array typedef `typedef int k_va_t[4];` poisons `k_va_t`
//!   with `AbiRefusal::UnreadableDeclaration` and forces the caller to
//!   `Unknown`.
//! * **Parameter ABI disagreement → `Unknown`:**
//!   a C declaration taking `int ap` against a `va_list` contract withdraws
//!   with `AbiRefusal::ParameterTypeDisagreement` and forces the caller to
//!   `Unknown`.
//!
//! All fixtures are LLP64-safe: `__SIZE_TYPE__` for `size_t`, `int` at scalar
//! contract positions (no plain `long`/`unsigned long`), no `typedef enum`,
//! `-> unit`, `ptr<mut, u8>`, `ptr<const, u8>`, `resource_released(p, nonnull)`,
//! and `resource_return_owned(nullable)` in `.qv` contracts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AbiOutcome, AbiRefusal, AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind,
    LegacyFunctionScope, LegacyFunctionSummary, ResourceContracts, UnrestrictedLegacyResult,
    analyze_unrestricted_c11, check_legacy_safety_certificate, declared_abi_census,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; `int` matches `i32` on both models.
const AGREED_VA_LIST_PRELUDE: &str = "\
typedef __SIZE_TYPE__ size_t;
typedef __builtin_va_list __gnuc_va_list;
typedef __gnuc_va_list va_list;
typedef __builtin_va_list va_list;
void *k_error_new_v(int code, const char *fmt, va_list ap);
void k_error_destroy(void *p);
";

const TEST_CONTRACTS: &str = r#"module contract;

extern fn k_error_new_v(code: i32, fmt: ptr<const, u8>, ap: va_list) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(code);
    ensures normal resource_borrowed(fmt);
    ensures normal resource_borrowed(ap);
    ensures normal resource_return_owned(nullable);
};

extern fn k_error_destroy(p: ptr<mut, u8>) -> unit
contract {
    requires resource_contract_v1;
    ensures normal resource_released(p, nonnull);
    ensures normal resource_return_none();
};
"#;

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "abi_duplicate_typedef_caller_verdicts.qv".to_owned(),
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
            eprintln!(
                "skipping Clang-dependent ABI-DUPLICATE-TYPEDEF-CALLER-VERDICTS test: {reason}"
            );
            false
        }
    }
}

fn census_outcome(source: &str, contracts: &ResourceContracts, function: &str) -> AbiOutcome {
    declared_abi_census(source, contracts)
        .into_iter()
        .find(|row| row.function == function)
        .unwrap_or_else(|| panic!("missing census row for `{function}`"))
        .outcome
}

fn analyze(source: &str, entry: &str, contracts: &ResourceContracts) -> LegacyFunctionSummary {
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source,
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
fn agreed_duplicate_va_list_typedef_certifies_balanced_caller_safe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let source = format!(
        "{AGREED_VA_LIST_PRELUDE}\n\
int k_error_new_balanced(int code, const char *fmt, ...) {{\n\
    va_list ap;\n\
    void *err;\n\
    __builtin_va_start(ap, fmt);\n\
    err = k_error_new_v(code, fmt, ap);\n\
    __builtin_va_end(ap);\n\
    if (err != 0) {{\n\
        k_error_destroy(err);\n\
        return 1;\n\
    }}\n\
    return 0;\n\
}}\n"
    );
    assert_eq!(
        census_outcome(&source, &loaded, "k_error_new_v"),
        AbiOutcome::Agreed,
        "glibc + Clang duplicate va_list typedefs must agree for k_error_new_v"
    );
    assert_eq!(
        census_outcome(&source, &loaded, "k_error_destroy"),
        AbiOutcome::Agreed,
        "k_error_destroy must agree"
    );

    let summary = analyze(&source, "k_error_new_balanced", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "balanced caller of agreed va_list callee must certify Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn agreed_duplicate_va_list_typedef_catches_leaking_caller_unsafe() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let source = format!(
        "{AGREED_VA_LIST_PRELUDE}\n\
int k_error_new_leaking(int code, const char *fmt, ...) {{\n\
    va_list ap;\n\
    void *err;\n\
    __builtin_va_start(ap, fmt);\n\
    err = k_error_new_v(code, fmt, ap);\n\
    __builtin_va_end(ap);\n\
    if (err != 0) {{\n\
        return 1;\n\
    }}\n\
    return 0;\n\
}}\n"
    );
    assert_eq!(
        census_outcome(&source, &loaded, "k_error_new_v"),
        AbiOutcome::Agreed,
        "agreed duplicate va_list typedef must keep k_error_new_v contract in force"
    );

    let summary = analyze(&source, "k_error_new_leaking", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unsafe,
        "caller dropping owned nullable result of agreed va_list callee must be Unsafe: {:?}",
        summary.diagnostics
    );
    assert!(
        summary
            .diagnostics
            .iter()
            .any(|diag| matches!(diag.kind, LegacyDiagnosticKind::Leak { .. })),
        "expected Leak diagnostic for dropped owned nullable result: {:?}",
        summary.diagnostics
    );
}

#[test]
fn agreed_duplicate_va_list_typedef_keeps_unbalanced_va_end_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let source = format!(
        "{AGREED_VA_LIST_PRELUDE}\n\
int k_error_new_missing_va_end(int code, const char *fmt, ...) {{\n\
    va_list ap;\n\
    void *err;\n\
    __builtin_va_start(ap, fmt);\n\
    err = k_error_new_v(code, fmt, ap);\n\
    if (err != 0) {{\n\
        k_error_destroy(err);\n\
        return 1;\n\
    }}\n\
    return 0;\n\
}}\n"
    );
    let summary = analyze(&source, "k_error_new_missing_va_end", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "caller omitting __builtin_va_end must stay fail-closed Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn disagreeing_duplicate_typedef_withdraws_contract_and_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let source = "\
typedef __SIZE_TYPE__ size_t;
typedef __builtin_va_list k_va_t;
void *k_error_new_v(int code, const char *fmt, k_va_t ap);
void k_error_destroy(void *p);

void k_shadow_scope(void) {
    typedef int k_va_t;
    k_va_t local = 0;
    (void)local;
}

int k_error_new_disagreeing(int code, const char *fmt, ...) {
    k_va_t ap;
    void *err;
    __builtin_va_start(ap, fmt);
    err = k_error_new_v(code, fmt, ap);
    __builtin_va_end(ap);
    if (err != 0) {
        k_error_destroy(err);
        return 1;
    }
    return 0;
}
";
    assert_eq!(
        census_outcome(source, &loaded, "k_error_new_v"),
        AbiOutcome::Withdrawn(AbiRefusal::UnreadableDeclaration),
        "disagreeing block-scope typedef must withdraw k_error_new_v as unreadable"
    );

    let summary = analyze(source, "k_error_new_disagreeing", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "caller of withdrawn disagreeing-typedef callee must fail closed Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn unread_shape_shadowing_typedef_withdraws_contract_and_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let source = "\
typedef __SIZE_TYPE__ size_t;
typedef __builtin_va_list k_va_t;
void *k_error_new_v(int code, const char *fmt, k_va_t ap);
void k_error_destroy(void *p);

void k_unread_shadow_scope(void) {
    typedef int k_va_t[4];
    k_va_t arr;
    arr[0] = 0;
    (void)arr;
}

int k_error_new_unread_shadow(int code, const char *fmt, ...) {
    k_va_t ap;
    void *err;
    __builtin_va_start(ap, fmt);
    err = k_error_new_v(code, fmt, ap);
    __builtin_va_end(ap);
    if (err != 0) {
        k_error_destroy(err);
        return 1;
    }
    return 0;
}
";
    assert_eq!(
        census_outcome(source, &loaded, "k_error_new_v"),
        AbiOutcome::Withdrawn(AbiRefusal::UnreadableDeclaration),
        "unread array typedef shadowing k_va_t must withdraw k_error_new_v"
    );

    let summary = analyze(source, "k_error_new_unread_shadow", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "caller of withdrawn unread-shadowed callee must fail closed Unknown: {:?}",
        summary.diagnostics
    );
}

#[test]
fn mismatched_parameter_abi_withdraws_contract_and_fails_closed_unknown() {
    if !clang_available() {
        return;
    }
    let loaded = contracts();
    let source = "\
typedef __SIZE_TYPE__ size_t;
void *k_error_new_v(int code, const char *fmt, int ap);
void k_error_destroy(void *p);

int k_error_new_abi_mismatch(int code, const char *fmt, int ap) {
    void *err = k_error_new_v(code, fmt, ap);
    if (err != 0) {
        k_error_destroy(err);
        return 1;
    }
    return 0;
}
";
    assert_eq!(
        census_outcome(source, &loaded, "k_error_new_v"),
        AbiOutcome::Withdrawn(AbiRefusal::ParameterTypeDisagreement),
        "C int parameter against va_list contract must withdraw with ParameterTypeDisagreement"
    );

    let summary = analyze(source, "k_error_new_abi_mismatch", &loaded);
    assert_eq!(
        summary.status,
        AnalysisStatus::Unknown,
        "caller of ABI-disagreeing callee must fail closed Unknown: {:?}",
        summary.diagnostics
    );
}
