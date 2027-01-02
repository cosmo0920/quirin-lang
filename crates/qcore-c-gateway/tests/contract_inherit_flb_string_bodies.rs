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

//! Card `CONTRACT-INHERIT-FLB-STRING-ASSUMPTIONS` (Batch 80):
//! exercises `static inline` `flb_strndup` / `flb_strdup` header bodies
//! (`flb_malloc` + `memcpy` + terminator / `strlen` forwarding) and their
//! caller sites against:
//!
//! * the inherited production contracts in
//!   `providers/quirin-provider-fluent-bit/contracts/fluent_bit/resource_string.qv`
//!   (`flb_strdup` / `flb_strndup` inheriting `libc::strdup` / `libc::strndup`),
//! * W4 bottom-up body inference (with `fluent_bit/resource_string.qv` omitted),
//! * checked specifications (`requires resource_body_checked;`).
//!
//! Positive controls verify that valid `static inline` `flb_strndup` and
//! `flb_strdup` bodies discharge the declared owned-nullable contract and
//! certify both the inline bodies and their callers `Safe` in all three modes.
//! Negative controls verify fail-closed behavior on leaking callers,
//! mismatched inline bodies (borrowing return, parameter release, unconditional
//! NULL return), leaking inline bodies, and C11 non-`static` `inline` bodies.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`).

#[path = "support/text.rs"]
mod text;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    LegacyProgramSummary, ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
};
use qcore_contract::contract_inclusion::{
    ContractLoadPath, PublishedContractCrate, derive_contract_namespace,
};
use qcore_contract::contract_loader::{PublishedModuleRef, load_resource_contract_selection};
use text::normalize_newlines;

const LIBC_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");
const LIBC_STRING: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/string.qv");
const FB_RESOURCE_MEMORY: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/resource_memory.qv"
);
const FB_RESOURCE_STRING: &str = include_str!(
    "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/resource_string.qv"
);

const BODY_CHECKED_SPECS: &str = r#"module contract;

extern fn flb_strdup(s: ptr<const, u8>) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_body_checked;
    ensures normal resource_borrowed(s);
    ensures normal resource_return_owned(nullable);
};

extern fn flb_strndup(s: ptr<const, u8>, n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_body_checked;
    ensures normal resource_borrowed(s);
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
"#;

// LLP64-safe declarations: `__SIZE_TYPE__` expands to `unsigned long` on LP64
// Linux and `unsigned long long` on LLP64 Windows, matching `usize`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *flb_malloc(size_t size);
void flb_free(void *ptr);
void *memcpy(void *dest, const void *src, size_t n);
size_t strlen(const char *s);
";

const VALID_STATIC_INLINE_BODIES: &str = r#"
static inline char *flb_strndup(const char *s, size_t n)
{
    char *str;
    str = flb_malloc(n + 1);
    if (!str) {
        return 0;
    }
    memcpy(str, s, n);
    str[n] = '\0';
    return str;
}

static inline char *flb_strdup(const char *s)
{
    size_t len = strlen(s);
    return flb_strndup(s, len);
}
"#;

fn krate(
    name: &str,
    dependencies: &[&str],
    modules: &[(&str, &str)],
) -> PublishedContractCrate {
    let map: BTreeMap<String, String> = modules
        .iter()
        .map(|(k, v)| ((*k).to_owned(), normalize_newlines(v)))
        .collect();
    let published = map.keys().cloned().collect();
    PublishedContractCrate {
        name: name.to_owned(),
        namespace: derive_contract_namespace(name).expect("provider crate name derives"),
        version: "0.1.0".to_owned(),
        dependencies: dependencies.iter().map(|d| (*d).to_owned()).collect(),
        modules: map,
        published,
    }
}

fn build_load_path() -> ContractLoadPath {
    ContractLoadPath::new(vec![
        krate(
            "quirin-provider-libc",
            &[],
            &[
                ("libc/memory.qv", LIBC_MEMORY),
                ("libc/string.qv", LIBC_STRING),
            ],
        ),
        krate(
            "quirin-provider-fluent-bit",
            &["quirin-provider-libc"],
            &[
                ("fluent_bit/resource_memory.qv", FB_RESOURCE_MEMORY),
                ("fluent_bit/resource_string.qv", FB_RESOURCE_STRING),
            ],
        ),
    ])
    .expect("fluent-bit string load path is valid")
}

fn with_flb_string_contracts() -> ResourceContracts {
    let load_path = build_load_path();
    load_resource_contract_selection(
        &load_path,
        BTreeMap::new(),
        &[
            PublishedModuleRef::new("quirin-provider-libc", "libc/memory.qv"),
            PublishedModuleRef::new("quirin-provider-libc", "libc/string.qv"),
            PublishedModuleRef::new("quirin-provider-fluent-bit", "fluent_bit/resource_memory.qv"),
            PublishedModuleRef::new("quirin-provider-fluent-bit", "fluent_bit/resource_string.qv"),
        ],
    )
    .expect("production fluent-bit string contracts load")
}

fn without_flb_string_contracts() -> ResourceContracts {
    let load_path = build_load_path();
    load_resource_contract_selection(
        &load_path,
        BTreeMap::new(),
        &[
            PublishedModuleRef::new("quirin-provider-libc", "libc/memory.qv"),
            PublishedModuleRef::new("quirin-provider-libc", "libc/string.qv"),
            PublishedModuleRef::new("quirin-provider-fluent-bit", "fluent_bit/resource_memory.qv"),
        ],
    )
    .expect("base fluent-bit memory + libc contracts load")
}

fn with_body_checked_specs() -> ResourceContracts {
    let load_path = build_load_path();
    load_resource_contract_selection(
        &load_path,
        BTreeMap::from([(
            "flb_string_body_checked.qv".to_owned(),
            BODY_CHECKED_SPECS.to_owned(),
        )]),
        &[
            PublishedModuleRef::new("quirin-provider-libc", "libc/memory.qv"),
            PublishedModuleRef::new("quirin-provider-libc", "libc/string.qv"),
            PublishedModuleRef::new("quirin-provider-fluent-bit", "fluent_bit/resource_memory.qv"),
        ],
    )
    .expect("body-checked fluent-bit string specs load")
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
                "skipping Clang-dependent CONTRACT-INHERIT-FLB-STRING-ASSUMPTIONS test: {reason}"
            );
            false
        }
    }
}

fn program(result: &UnrestrictedLegacyResult) -> &LegacyProgramSummary {
    match result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        }
        | UnrestrictedLegacyResult::Unsafe(summary) => summary,
        UnrestrictedLegacyResult::Safe(certificate) => &certificate.summary,
        other => panic!("expected an analyzable summary: {other:?}"),
    }
}

fn analyse(contracts: &ResourceContracts, body: &str, entry: &str) -> LegacyProgramSummary {
    let source = format!("{DECLARATIONS}{body}\n");
    let result = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    program(&result).clone()
}

fn function<'a>(summary: &'a LegacyProgramSummary, name: &str) -> &'a LegacyFunctionSummary {
    summary
        .functions
        .get(name)
        .unwrap_or_else(|| panic!("missing function `{name}`"))
}

#[test]
fn static_inline_flb_string_bodies_discharge_inherited_contracts_and_caller_safe() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "{VALID_STATIC_INLINE_BODIES}\n\
void caller_ok(const char *src, size_t n)\n\
{{\n\
    char *a = flb_strndup(src, n);\n\
    char *b = flb_strdup(src);\n\
    flb_free(a);\n\
    flb_free(b);\n\
}}\n"
    );

    for (label, contracts) in [
        ("inherited production contracts", with_flb_string_contracts()),
        ("W4 body-derived summaries", without_flb_string_contracts()),
        ("resource_body_checked specs", with_body_checked_specs()),
    ] {
        let summary = analyse(&contracts, &body, "caller_ok");
        for name in ["flb_strndup", "flb_strdup", "caller_ok"] {
            let row = function(&summary, name);
            assert_eq!(
                row.status, AnalysisStatus::Safe,
                "{label}: expected `{name}` to be Safe, got {:?} with {:?}",
                row.status, row.diagnostics
            );
            assert!(
                row.diagnostics.is_empty(),
                "{label}: unexpected diagnostics for `{name}`: {:?}",
                row.diagnostics
            );
        }
    }
}

#[test]
fn caller_leaking_flb_string_results_is_refused() {
    if !clang_available() {
        return;
    }
    let body = format!(
        "{VALID_STATIC_INLINE_BODIES}\n\
void caller_leaks_both(const char *src, size_t n)\n\
{{\n\
    char *a = flb_strndup(src, n);\n\
    char *b = flb_strdup(src);\n\
    (void) a;\n\
    (void) b;\n\
}}\n"
    );

    for (label, contracts) in [
        ("inherited production contracts", with_flb_string_contracts()),
        ("W4 body-derived summaries", without_flb_string_contracts()),
    ] {
        let summary = analyse(&contracts, &body, "caller_leaks_both");
        let caller = function(&summary, "caller_leaks_both");
        assert_eq!(
            caller.status,
            AnalysisStatus::Unsafe,
            "{label}: leaking caller must be Unsafe, got {:?} with {:?}",
            caller.status,
            caller.diagnostics
        );
    }
}

#[test]
fn mismatched_static_inline_borrowing_return_is_withdrawn_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = r#"
static inline char *flb_strndup(const char *s, size_t n)
{
    (void) n;
    return (char *) s;
}

void caller_borrowing_mismatch(const char *src, size_t n)
{
    char *dup = flb_strndup(src, n);
    flb_free(dup);
}
"#;
    let contracts = with_flb_string_contracts();
    let summary = analyse(&contracts, body, "caller_borrowing_mismatch");
    let wrapper = function(&summary, "flb_strndup");
    let caller = function(&summary, "caller_borrowing_mismatch");

    assert_ne!(
        wrapper.status,
        AnalysisStatus::Safe,
        "mismatched borrowing flb_strndup must not be Safe: {:?}",
        wrapper.diagnostics
    );
    assert_ne!(
        caller.status,
        AnalysisStatus::Safe,
        "caller of contradicted flb_strndup must fail closed: {:?}",
        caller.diagnostics
    );
}

#[test]
fn mismatched_static_inline_releasing_param_is_withdrawn_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = r#"
static inline char *flb_strdup(const char *s)
{
    flb_free((void *) s);
    return 0;
}

void caller_releasing_mismatch(const char *src)
{
    char *dup = flb_strdup(src);
    flb_free(dup);
}
"#;
    let contracts = with_flb_string_contracts();
    let summary = analyse(&contracts, body, "caller_releasing_mismatch");
    let wrapper = function(&summary, "flb_strdup");
    let caller = function(&summary, "caller_releasing_mismatch");

    assert_ne!(
        wrapper.status,
        AnalysisStatus::Safe,
        "releasing-param flb_strdup must not be Safe: {:?}",
        wrapper.diagnostics
    );
    assert!(
        wrapper
            .diagnostics
            .iter()
            .any(|d| matches!(d.kind, LegacyDiagnosticKind::SummaryConflict { .. })),
        "expected SummaryConflict on contradicted flb_strdup: {:?}",
        wrapper.diagnostics
    );
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "caller of contradicted flb_strdup must fail closed to Unknown: {:?}",
        caller.diagnostics
    );
}

#[test]
fn mismatched_static_inline_null_only_is_withdrawn_fail_closed() {
    if !clang_available() {
        return;
    }
    let body = r#"
static inline char *flb_strndup(const char *s, size_t n)
{
    (void) s;
    (void) n;
    return 0;
}

void caller_null_only_mismatch(const char *src, size_t n)
{
    char *dup = flb_strndup(src, n);
    flb_free(dup);
}
"#;
    let contracts = with_flb_string_contracts();
    let summary = analyse(&contracts, body, "caller_null_only_mismatch");
    let wrapper = function(&summary, "flb_strndup");
    let caller = function(&summary, "caller_null_only_mismatch");

    assert_ne!(
        wrapper.status,
        AnalysisStatus::Safe,
        "null-only flb_strndup must not be Safe: {:?}",
        wrapper.diagnostics
    );
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "caller of null-only contradicted flb_strndup must fail closed to Unknown: {:?}",
        caller.diagnostics
    );
}

#[test]
fn leaking_static_inline_body_fails_closed_for_body_and_body_checked_callers() {
    if !clang_available() {
        return;
    }
    let body = r#"
static inline char *flb_strndup(const char *s, size_t n)
{
    char *leak = flb_malloc(8);
    char *str = flb_malloc(n + 1);
    (void) leak;
    if (!str) {
        return 0;
    }
    memcpy(str, s, n);
    str[n] = '\0';
    return str;
}

void caller_of_leaking_wrapper(const char *src, size_t n)
{
    char *dup = flb_strndup(src, n);
    flb_free(dup);
}
"#;

    // 1. W4 body-derived mode: leaking wrapper is Unsafe and publishes no summary;
    //    caller fails closed to Unknown.
    let w4 = analyse(&without_flb_string_contracts(), body, "caller_of_leaking_wrapper");
    assert_eq!(
        function(&w4, "flb_strndup").status,
        AnalysisStatus::Unsafe,
        "leaking static inline body must be Unsafe under W4"
    );
    assert_eq!(
        function(&w4, "caller_of_leaking_wrapper").status,
        AnalysisStatus::Unknown,
        "caller of leaking static inline body must fail closed to Unknown under W4"
    );

    // 2. Checked specification mode (`requires resource_body_checked;`):
    //    leaking wrapper fails to establish the spec; spec is withdrawn and
    //    caller fails closed to Unknown.
    let checked = analyse(&with_body_checked_specs(), body, "caller_of_leaking_wrapper");
    assert_ne!(
        function(&checked, "flb_strndup").status,
        AnalysisStatus::Safe,
        "leaking static inline body must never be Safe under resource_body_checked"
    );
    assert_eq!(
        function(&checked, "caller_of_leaking_wrapper").status,
        AnalysisStatus::Unknown,
        "caller must fail closed to Unknown when resource_body_checked withdraws a leaking body"
    );

    // 3. Unchecked inherited production assumption: defining body still reports Unsafe.
    let inherited = analyse(&with_flb_string_contracts(), body, "caller_of_leaking_wrapper");
    assert_eq!(
        function(&inherited, "flb_strndup").status,
        AnalysisStatus::Unsafe,
        "leaking static inline body must still be Unsafe on its own row under inherited contracts"
    );
}

#[test]
fn external_inline_flb_strndup_never_publishes_w4_summary() {
    if !clang_available() {
        return;
    }
    let body = r#"
inline char *flb_strndup(const char *s, size_t n)
{
    char *str;
    str = flb_malloc(n + 1);
    if (!str) {
        return 0;
    }
    memcpy(str, s, n);
    str[n] = '\0';
    return str;
}

void caller_of_external_inline(const char *src, size_t n)
{
    char *dup = flb_strndup(src, n);
    flb_free(dup);
}
"#;
    let summary = analyse(&without_flb_string_contracts(), body, "caller_of_external_inline");
    let caller = function(&summary, "caller_of_external_inline");
    assert_eq!(
        caller.status,
        AnalysisStatus::Unknown,
        "non-static inline flb_strndup (C11 6.7.4p7) must not publish a W4 summary: {:?}",
        caller.diagnostics
    );
}
