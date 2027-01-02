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

//! Card `W46-HEADER-INLINE-DECLARED-UNCHECKED` (Batch 81):
//! exercises the premise distinction between trusted-assumption header
//! declarations (no `requires resource_body_checked;`) and body-checked
//! `static inline` specifications (`requires resource_body_checked;`) as well
//! as undeclared W4 bottom-up `static inline` derivation.
//!
//! Positive and negative controls cover:
//!
//! * **Absent header body (declaration-only):** a trusted-assumption
//!   declaration discharges callers as an unchecked premise (`Safe`), whereas
//!   `requires resource_body_checked;` withdraws (`NoBody`) and fails closed
//!   to `Unknown` in both `analyze_unrestricted_c11` and `analyze_legacy_c11`.
//! * **Unmodeled `static inline` body (atomic builtin, e.g. `rd_atomic32_get`):**
//!   W4 publishes no summary (`ModeOutcome::NoSummary`); the trusted-assumption
//!   declaration remains an unchecked premise (`Safe`), while both
//!   `requires resource_body_checked;` and undeclared W4-only fail closed to
//!   `Unknown`.
//! * **Validated agreeing `static inline` body:** trusted-assumption
//!   (`ModeOutcome::Agreed`), `requires resource_body_checked;`, and undeclared
//!   W4-only all certify callers `Safe`.
//! * **Contradicted `static inline` body (releases a declared-borrowed arg):**
//!   `ModeGate` withdraws the trusted declaration
//!   (`ModeOutcome::Contradicted(ModeRefusal::ParameterCustodyContradiction)`)
//!   so callers fail closed to `Unknown`; `requires resource_body_checked;`
//!   withdraws the specification so a caller assuming borrowed custody is
//!   caught (`Unsafe`, double-free) and the defining body is never `Safe`.
//! * **Leaking `static inline` body:** `requires resource_body_checked;` and
//!   undeclared W4-only both refuse callers (`Unknown`) and never certify the
//!   leaking body `Safe`.
//! * **Refuted header callee (`refuted_by_body`):** both trusted-assumption
//!   and `requires resource_body_checked;` fail closed to `Unknown` at caller
//!   sites.
//! * **Non-`static` `inline` body (C11 6.7.4p7):** both
//!   `requires resource_body_checked;` and undeclared W4-only refuse callers
//!   (`Unknown`) because an external definition may be called at link time.
//! * **Caller misuse:** a caller leaking an owned allocation after invoking a
//!   borrowing header callee is `Unsafe` under both modes.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`, `.qv` module extensions).

#[path = "support/text.rs"]
mod text;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::declared_modes::{ModeOutcome, ModeRefusal, declared_mode_census};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_legacy_c11, analyze_unrestricted_c11,
};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_schemas::contract_refutation::{ContractRefutation, RefutationKind};
use text::normalize_newlines;

const LIBC_MEMORY: &str =
    include_str!("../../../providers/quirin-provider-libc/contracts/libc/memory.qv");

const TRUSTED_HEADER_CONTRACT: &str = r#"module contract;

extern fn hdr_probe(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;

const BODY_CHECKED_HEADER_CONTRACT: &str = r#"module contract;

extern fn hdr_probe(p: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    requires resource_body_checked;
    ensures normal resource_borrowed(p);
    ensures normal resource_return_none();
};
"#;

// LLP64-safe declarations: `__SIZE_TYPE__` expands to `unsigned long` on LP64
// Linux and `unsigned long long` on LLP64 Windows, matching `usize`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *malloc(size_t size);
void free(void *ptr);
";

fn load_contracts(extra: Option<(&str, &str)>) -> ResourceContracts {
    let mut sources = BTreeMap::from([(
        "libc/memory.qv".to_owned(),
        normalize_newlines(LIBC_MEMORY),
    )]);
    if let Some((name, text)) = extra {
        sources.insert(name.to_owned(), normalize_newlines(text));
    }
    load_resource_contract_sources(&sources)
        .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn trusted_contracts() -> ResourceContracts {
    load_contracts(Some(("header/trusted.qv", TRUSTED_HEADER_CONTRACT)))
}

fn body_checked_contracts() -> ResourceContracts {
    load_contracts(Some((
        "header/body_checked.qv",
        BODY_CHECKED_HEADER_CONTRACT,
    )))
}

fn undeclared_contracts() -> ResourceContracts {
    load_contracts(None)
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent W46-HEADER-INLINE test: {reason}");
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
        .unwrap_or_else(|| panic!("missing function `{name}` in summary"))
}

#[test]
fn absent_header_body_trusted_premise_vs_body_checked_fails_closed() {
    if !clang_available() {
        return;
    }
    let body = r#"
int hdr_probe(void *p);

int caller_absent_body(void)
{
    void *p = malloc(16);
    if (!p) {
        return 0;
    }
    int v = hdr_probe(p);
    free(p);
    return v;
}
"#;
    // 1. Trusted-assumption declaration: absent body stays an unchecked premise,
    //    so a well-behaved caller is Safe.
    let trusted = analyse(&trusted_contracts(), body, "caller_absent_body");
    assert_eq!(
        function(&trusted, "caller_absent_body").status,
        AnalysisStatus::Safe,
        "trusted-assumption declaration with absent body should discharge well-behaved caller: {:?}",
        function(&trusted, "caller_absent_body").diagnostics
    );

    // 2. Checked specification (`requires resource_body_checked;`): absent body
    //    withdraws with NoBody, so the caller fails closed to Unknown.
    let checked = analyse(&body_checked_contracts(), body, "caller_absent_body");
    assert_eq!(
        function(&checked, "caller_absent_body").status,
        AnalysisStatus::Unknown,
        "requires resource_body_checked must fail closed when header body is absent: {:?}",
        function(&checked, "caller_absent_body").diagnostics
    );

    // 3. Single-function entry point (`analyze_legacy_c11`) must likewise
    //    enforce `requires resource_body_checked;` fail-closed when body is absent.
    let single_source = r#"
int hdr_probe(void *p);

int caller_single(void *p)
{
    return hdr_probe(p);
}
"#;
    let single_checked = analyze_legacy_c11(
        single_source,
        "caller_single",
        &body_checked_contracts(),
    )
    .expect("single-function fixture accepted by Clang");
    assert_eq!(
        single_checked.status,
        AnalysisStatus::Unknown,
        "analyze_legacy_c11 must withdraw resource_body_checked when body is absent: {:?}",
        single_checked.diagnostics
    );
}

#[test]
fn unmodeled_atomic_static_inline_trusted_premise_vs_body_checked_fails_closed() {
    if !clang_available() {
        return;
    }
    // Mirrors an unmodeled `static inline` header body whose sole operation is
    // an opaque helper outside W4 (e.g. an unmodeled builtin/asm primitive).
    let body = r#"
extern int unmodeled_atomic_builtin(void *p);

static inline int hdr_probe(void *p)
{
    return unmodeled_atomic_builtin(p);
}

int caller_atomic_inline(void)
{
    void *p = malloc(sizeof(int));
    if (!p) {
        return 0;
    }
    int v = hdr_probe(p);
    free(p);
    return v;
}
"#;
    // Mode census records NoSummary for the unmodeled static inline body.
    let trusted = trusted_contracts();
    let census = declared_mode_census(body, &trusted);
    let probe_row = census
        .iter()
        .find(|row| row.function == "hdr_probe")
        .expect("hdr_probe present in mode census");
    assert_eq!(
        probe_row.outcome,
        ModeOutcome::NoSummary,
        "unmodeled static inline should yield ModeOutcome::NoSummary, got {probe_row:?}"
    );

    // 1. Trusted-assumption declaration over an unmodeled body without an
    //    unread member base: remains an unchecked premise, so a well-behaved
    //    caller is Safe.
    let trusted_summary = analyse(&trusted, body, "caller_atomic_inline");
    assert_eq!(
        function(&trusted_summary, "caller_atomic_inline").status,
        AnalysisStatus::Safe,
        "trusted-assumption declaration over unmodeled body remains an unchecked premise: {:?}",
        function(&trusted_summary, "caller_atomic_inline").diagnostics
    );

    // 2. Checked specification (`requires resource_body_checked;`): unmodeled
    //    body fails to establish the spec -> withdrawn -> caller is Unknown.
    let checked_summary = analyse(&body_checked_contracts(), body, "caller_atomic_inline");
    assert_ne!(
        function(&checked_summary, "hdr_probe").status,
        AnalysisStatus::Safe,
        "unmodeled static inline body must not be Safe under resource_body_checked"
    );
    assert_eq!(
        function(&checked_summary, "caller_atomic_inline").status,
        AnalysisStatus::Unknown,
        "caller of unmodeled static inline must fail closed to Unknown under resource_body_checked: {:?}",
        function(&checked_summary, "caller_atomic_inline").diagnostics
    );

    // 3. Undeclared W4-only: publishes no summary -> caller is Unknown.
    let w4_summary = analyse(&undeclared_contracts(), body, "caller_atomic_inline");
    assert_eq!(
        function(&w4_summary, "caller_atomic_inline").status,
        AnalysisStatus::Unknown,
        "undeclared unmodeled static inline must fail closed to Unknown under W4: {:?}",
        function(&w4_summary, "caller_atomic_inline").diagnostics
    );
}

#[test]
fn validated_agreeing_static_inline_body_discharges_all_three_modes() {
    if !clang_available() {
        return;
    }
    let body = r#"
static inline int hdr_probe(void *p)
{
    if (!p) {
        return 0;
    }
    return 1;
}

int caller_valid_inline(void)
{
    void *p = malloc(16);
    if (!p) {
        return 0;
    }
    int v = hdr_probe(p);
    free(p);
    return v;
}
"#;
    let trusted = trusted_contracts();
    let census = declared_mode_census(body, &trusted);
    let probe_row = census
        .iter()
        .find(|row| row.function == "hdr_probe")
        .expect("hdr_probe present in mode census");
    assert_eq!(
        probe_row.outcome,
        ModeOutcome::Agreed,
        "agreeing static inline body should yield ModeOutcome::Agreed, got {probe_row:?}"
    );

    for (label, contracts) in [
        ("trusted assumption", trusted),
        ("resource_body_checked", body_checked_contracts()),
        ("undeclared W4", undeclared_contracts()),
    ] {
        let summary = analyse(&contracts, body, "caller_valid_inline");
        assert_eq!(
            function(&summary, "hdr_probe").status,
            AnalysisStatus::Safe,
            "{label}: valid static inline body should be Safe: {:?}",
            function(&summary, "hdr_probe").diagnostics
        );
        assert_eq!(
            function(&summary, "caller_valid_inline").status,
            AnalysisStatus::Safe,
            "{label}: caller of valid static inline body should be Safe: {:?}",
            function(&summary, "caller_valid_inline").diagnostics
        );
    }
}

#[test]
fn contradicted_static_inline_body_fails_closed_for_trusted_and_body_checked() {
    if !clang_available() {
        return;
    }
    // Body frees `p`, contradicting declared `resource_borrowed(p)`.
    let body = r#"
static inline int hdr_probe(void *p)
{
    free(p);
    return 1;
}

int caller_contradicted_inline(void)
{
    void *p = malloc(16);
    if (!p) {
        return 0;
    }
    int v = hdr_probe(p);
    free(p);
    return v;
}
"#;
    // 1. Trusted-assumption declaration: ModeGate withdraws with ParameterCustodyContradiction,
    //    so the caller fails closed to Unknown and the defining body is not Safe.
    let trusted = trusted_contracts();
    let census = declared_mode_census(body, &trusted);
    let probe_row = census
        .iter()
        .find(|row| row.function == "hdr_probe")
        .expect("hdr_probe present in mode census");
    assert_eq!(
        probe_row.outcome,
        ModeOutcome::Contradicted(ModeRefusal::ParameterCustodyContradiction),
        "freeing a declared-borrowed param must be Contradicted(ParameterCustodyContradiction): {probe_row:?}"
    );
    let trusted_summary = analyse(&trusted, body, "caller_contradicted_inline");
    assert_ne!(
        function(&trusted_summary, "hdr_probe").status,
        AnalysisStatus::Safe,
        "contradicted static inline body must not be Safe"
    );
    assert_eq!(
        function(&trusted_summary, "caller_contradicted_inline").status,
        AnalysisStatus::Unknown,
        "caller of ModeGate-withdrawn static inline must fail closed to Unknown: {:?}",
        function(&trusted_summary, "caller_contradicted_inline").diagnostics
    );

    // 2. Checked specification (`requires resource_body_checked;`): spec is
    //    withdrawn (`NotEstablished`); defining body is not Safe, and caller
    //    is never Safe (caught as double-free via W4's validated releasing summary).
    let checked_summary = analyse(&body_checked_contracts(), body, "caller_contradicted_inline");
    assert_ne!(
        function(&checked_summary, "hdr_probe").status,
        AnalysisStatus::Safe,
        "contradicted static inline body must not be Safe under resource_body_checked"
    );
    assert_ne!(
        function(&checked_summary, "caller_contradicted_inline").status,
        AnalysisStatus::Safe,
        "caller assuming borrowed custody over freeing static inline must never be Safe: {:?}",
        function(&checked_summary, "caller_contradicted_inline").diagnostics
    );
}

#[test]
fn leaking_static_inline_body_fails_closed_under_body_checked_and_w4() {
    if !clang_available() {
        return;
    }
    let body = r#"
static inline int hdr_probe(void *p)
{
    void *leak = malloc(8);
    (void) leak;
    if (!p) {
        return 0;
    }
    return 1;
}

int caller_leaking_inline(void)
{
    void *p = malloc(16);
    if (!p) {
        return 0;
    }
    int v = hdr_probe(p);
    free(p);
    return v;
}
"#;
    // 1. Checked specification (`requires resource_body_checked;`): leaking body
    //    fails to establish the spec -> withdrawn -> caller fails closed to Unknown.
    let checked = analyse(&body_checked_contracts(), body, "caller_leaking_inline");
    assert_ne!(
        function(&checked, "hdr_probe").status,
        AnalysisStatus::Safe,
        "leaking static inline body must never be Safe under resource_body_checked"
    );
    assert_eq!(
        function(&checked, "caller_leaking_inline").status,
        AnalysisStatus::Unknown,
        "caller of leaking static inline must fail closed to Unknown under resource_body_checked: {:?}",
        function(&checked, "caller_leaking_inline").diagnostics
    );

    // 2. Undeclared W4-only: leaking body is Unsafe and publishes no summary -> caller Unknown.
    let w4 = analyse(&undeclared_contracts(), body, "caller_leaking_inline");
    assert_eq!(
        function(&w4, "hdr_probe").status,
        AnalysisStatus::Unsafe,
        "leaking static inline body must be Unsafe under W4"
    );
    assert_eq!(
        function(&w4, "caller_leaking_inline").status,
        AnalysisStatus::Unknown,
        "caller of leaking static inline must fail closed to Unknown under W4"
    );
}

#[test]
fn refuted_header_declaration_fails_closed_for_trusted_and_body_checked() {
    if !clang_available() {
        return;
    }
    let body = r#"
static inline int hdr_probe(void *p)
{
    if (!p) {
        return 0;
    }
    return 1;
}

int caller_refuted_inline(void)
{
    void *p = malloc(16);
    if (!p) {
        return 0;
    }
    int v = hdr_probe(p);
    free(p);
    return v;
}
"#;
    let refutation_table = BTreeMap::from([(
        "hdr_probe".to_owned(),
        vec![ContractRefutation {
            unit: "other_unit.c".into(),
            kind: RefutationKind::CustodyDuty,
            clause: "mode-parameter-contradiction".into(),
            origin: None,
            reason: "refuted by defining unit in phase 1".into(),
        }],
    )]);

    for (label, mut contracts) in [
        ("trusted assumption", trusted_contracts()),
        ("resource_body_checked", body_checked_contracts()),
    ] {
        contracts.set_refuted_by_body(&refutation_table);
        let summary = analyse(&contracts, body, "caller_refuted_inline");
        assert_eq!(
            function(&summary, "caller_refuted_inline").status,
            AnalysisStatus::Unknown,
            "{label}: caller of refuted header callee must fail closed to Unknown: {:?}",
            function(&summary, "caller_refuted_inline").diagnostics
        );
    }
}

#[test]
fn external_inline_body_fails_closed_under_body_checked_and_w4() {
    if !clang_available() {
        return;
    }
    // Non-`static` `inline` (C11 6.7.4p7): calls may invoke an external definition
    // in another translation unit, so this inline body cannot establish
    // `requires resource_body_checked;` or publish a W4 summary.
    let body = r#"
inline int hdr_probe(void *p)
{
    if (!p) {
        return 0;
    }
    return 1;
}

int caller_external_inline(void)
{
    void *p = malloc(16);
    if (!p) {
        return 0;
    }
    int v = hdr_probe(p);
    free(p);
    return v;
}
"#;
    let checked = analyse(&body_checked_contracts(), body, "caller_external_inline");
    assert_ne!(
        function(&checked, "hdr_probe").status,
        AnalysisStatus::Safe,
        "external inline body must not be Safe under resource_body_checked: {:?}",
        function(&checked, "hdr_probe").diagnostics
    );
    assert_eq!(
        function(&checked, "caller_external_inline").status,
        AnalysisStatus::Unknown,
        "caller of external inline body must fail closed to Unknown under resource_body_checked: {:?}",
        function(&checked, "caller_external_inline").diagnostics
    );

    let w4 = analyse(&undeclared_contracts(), body, "caller_external_inline");
    assert_eq!(
        function(&w4, "caller_external_inline").status,
        AnalysisStatus::Unknown,
        "caller of external inline body must fail closed to Unknown under W4: {:?}",
        function(&w4, "caller_external_inline").diagnostics
    );
}

#[test]
fn caller_leaking_owned_resource_after_borrowing_header_inline_is_unsafe() {
    if !clang_available() {
        return;
    }
    let body = r#"
static inline int hdr_probe(void *p)
{
    if (!p) {
        return 0;
    }
    return 1;
}

int caller_leaks_after_probe(void)
{
    void *p = malloc(16);
    if (!p) {
        return 0;
    }
    return hdr_probe(p);
}
"#;
    for (label, contracts) in [
        ("trusted assumption", trusted_contracts()),
        ("resource_body_checked", body_checked_contracts()),
        ("undeclared W4", undeclared_contracts()),
    ] {
        let summary = analyse(&contracts, body, "caller_leaks_after_probe");
        assert_eq!(
            function(&summary, "caller_leaks_after_probe").status,
            AnalysisStatus::Unsafe,
            "{label}: caller leaking after borrowing static inline must be Unsafe: {:?}",
            function(&summary, "caller_leaks_after_probe").diagnostics
        );
    }
}
