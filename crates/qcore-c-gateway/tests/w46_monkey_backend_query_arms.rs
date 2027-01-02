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

//! Card `W46-MONKEY-BACKEND-QUERY-ARMS` (Batch 82):
//! verifies multi-backend dispatch (`mk_event_backend` -> `_mk_event_backend`)
//! and static-result handling across all five Monkey backend implementation
//! files (`mk_event_epoll.c`, `mk_event_kqueue.c`, `mk_event_select.c`,
//! `mk_event_poll.c`, `mk_event_libevent.c`) plus fail-closed negative controls.
//!
//! - Positive controls:
//!   1. Every one of the five backend arms returning a static string literal
//!      (`"epoll"`, `"kqueue"`, `"libkqueue"`, `"select"`, `"poll"`,
//!      `"libevent"`) establishes `requires resource_body_checked; ensures
//!      normal resource_return_none();` on `mk_event_backend`, agrees with a
//!      trusted `resource_return_none()` declaration (`ModeOutcome::Agreed`),
//!      certifies callers `Safe` (including `check_legacy_safety_certificate`),
//!      and admits a static-result pointer store (`ctx->backend =
//!      mk_event_backend();`) into an untracked struct field.
//! - Negative fail-closed controls:
//!   2. A heap-allocating backend arm (`return q_alloc(16);`) contradicts
//!      `resource_return_none()`: under `requires resource_body_checked;` it
//!      withdraws (`NotEstablished`) and fails closed; under a trusted
//!      `resource_return_none()` declaration `ModeGate` withdraws it with
//!      `ModeRefusal::ResultCustodyContradiction` so both `mk_event_backend`
//!      and callers fail closed (`Unknown`); under undeclared W4-only a caller
//!      discarding the result is caught as `Unsafe` (leaked heap allocation).
//!   3. An unmodeled backend arm (`return unknown_backend_query();`) fails
//!      closed (`Unknown`) under `requires resource_body_checked;` and under
//!      undeclared W4-only, both for direct calls and static-result stores.
//!   4. A non-`static` `inline` `_mk_event_backend` (C11 6.7.4p7) fails closed
//!      (`Unknown`) under `requires resource_body_checked;`.
//!   5. Caller custody misuse: freeing the static-result pointer returned by
//!      `mk_event_backend()` never certifies `Safe`; overwriting a tracked
//!      heap member with `mk_event_backend()` never certifies `Safe`; leaking
//!      an unrelated owned allocation after calling `mk_event_backend()` is
//!      caught as `Unsafe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` for `size_t`, no plain `long`
//! at contract positions, no `typedef enum`, `.qv` contract modules using
//! `-> unit` and `ptr<mut, u8>`). Contracts are synthetic test assumptions,
//! not library facts.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::declared_modes::{ModeOutcome, ModeRefusal, declared_mode_census};
use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe C declarations: `__SIZE_TYPE__` matches `usize` on both LP64
// Linux and LLP64 Windows; no plain `long` at contract positions and no
// `typedef enum`.
const BASE_C_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
void *q_alloc(size_t n);
void q_free(void *p);
struct mk_backend_ctx { char *backend; int flags; };
";

const ALLOC_CONTRACTS_QV: &str = "\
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
";

const BODY_CHECKED_BACKEND_QV: &str = "\
module contract;

extern fn mk_event_backend() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_body_checked;
    ensures normal resource_return_none();
};
";

const BODY_CHECKED_BOTH_QV: &str = "\
module contract;

extern fn _mk_event_backend() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_body_checked;
    ensures normal resource_return_none();
};

extern fn mk_event_backend() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    requires resource_body_checked;
    ensures normal resource_return_none();
};
";

const TRUSTED_BACKEND_QV: &str = "\
module contract;

extern fn mk_event_backend() -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_return_none();
};
";

fn load_contracts(extra: Option<(&str, &str)>) -> ResourceContracts {
    let mut sources =
        BTreeMap::from([("alloc/memory.qv".to_owned(), ALLOC_CONTRACTS_QV.to_owned())]);
    if let Some((name, text)) = extra {
        sources.insert(name.to_owned(), text.to_owned());
    }
    load_resource_contract_sources(&sources)
        .unwrap_or_else(|error| panic!("contract text rejected: {error}"))
}

fn body_checked_contracts() -> ResourceContracts {
    load_contracts(Some((
        "monkey/mk_event_backend_checked.qv",
        BODY_CHECKED_BACKEND_QV,
    )))
}

fn body_checked_both_contracts() -> ResourceContracts {
    load_contracts(Some((
        "monkey/mk_event_backend_both_checked.qv",
        BODY_CHECKED_BOTH_QV,
    )))
}

fn trusted_contracts() -> ResourceContracts {
    load_contracts(Some((
        "monkey/mk_event_backend_trusted.qv",
        TRUSTED_BACKEND_QV,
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
            eprintln!("skipping Clang-dependent W46-MONKEY-BACKEND-QUERY-ARMS test: {reason}");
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

fn analyse_raw(
    contracts: &ResourceContracts,
    body: &str,
    entry: &str,
) -> UnrestrictedLegacyResult {
    let source = format!("{BASE_C_DECLS}{body}\n");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        entry,
        contracts,
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

fn analyse(contracts: &ResourceContracts, body: &str, entry: &str) -> LegacyProgramSummary {
    program(&analyse_raw(contracts, body, entry)).clone()
}

fn function<'a>(summary: &'a LegacyProgramSummary, name: &str) -> &'a LegacyFunctionSummary {
    summary
        .functions
        .get(name)
        .unwrap_or_else(|| panic!("missing function `{name}` in summary"))
}

/// All five Monkey backend implementation files and the six static string
/// literals they return (`mk_event_kqueue.c` returns `"kqueue"` or
/// `"libkqueue"` depending on `#ifdef __LIBKQUEUE__`).
const MONKEY_BACKEND_ARMS: &[(&str, &str)] = &[
    ("mk_event_epoll.c", "epoll"),
    ("mk_event_kqueue.c", "kqueue"),
    ("mk_event_kqueue.c#libkqueue", "libkqueue"),
    ("mk_event_select.c", "select"),
    ("mk_event_poll.c", "poll"),
    ("mk_event_libevent.c", "libevent"),
];

#[test]
fn all_five_monkey_backend_static_literal_arms_certify_safe_and_admit_static_store() {
    if !clang_available() {
        return;
    }

    for &(backend_file, literal) in MONKEY_BACKEND_ARMS {
        let body = format!(
            r#"
static inline char *_mk_event_backend(void)
{{
    return "{literal}";
}}

char *mk_event_backend(void)
{{
    return _mk_event_backend();
}}

int caller_query_and_store(struct mk_backend_ctx *ctx)
{{
    void *buf = q_alloc(32);
    if (!buf) {{
        return -1;
    }}
    char *name = mk_event_backend();
    ctx->backend = mk_event_backend();
    q_free(buf);
    return name != (void *)0 ? 1 : 0;
}}
"#
        );

        // 1. Body-checked specification (`requires resource_body_checked;`)
        //    settles cleanly and produces a recheckable Safe certificate.
        let checked_result =
            analyse_raw(&body_checked_contracts(), &body, "caller_query_and_store");
        match &checked_result {
            UnrestrictedLegacyResult::Safe(certificate) => {
                check_legacy_safety_certificate(certificate).unwrap_or_else(|err| {
                    panic!("{backend_file} ({literal}): certificate recheck failed: {err:?}")
                });
                assert_eq!(
                    function(&certificate.summary, "mk_event_backend").status,
                    AnalysisStatus::Safe,
                    "{backend_file} ({literal}): mk_event_backend must be Safe"
                );
                assert_eq!(
                    function(&certificate.summary, "caller_query_and_store").status,
                    AnalysisStatus::Safe,
                    "{backend_file} ({literal}): caller must be Safe"
                );
            }
            other => panic!(
                "{backend_file} ({literal}): expected Safe under body-checked spec, got {other:?}"
            ),
        }

        // 2. Trusted `resource_return_none()` declaration agrees with the
        //    W4-derived summary (`ModeOutcome::Agreed`).
        let source = format!("{BASE_C_DECLS}{body}\n");
        let trusted = trusted_contracts();
        let census = declared_mode_census(&source, &trusted);
        assert_eq!(
            census
                .iter()
                .find(|r| r.function == "mk_event_backend")
                .map(|r| r.outcome),
            Some(ModeOutcome::Agreed),
            "{backend_file} ({literal}): trusted declaration must agree with derived summary"
        );
        let trusted_summary = analyse(&trusted, &body, "caller_query_and_store");
        assert_eq!(
            function(&trusted_summary, "caller_query_and_store").status,
            AnalysisStatus::Safe,
            "{backend_file} ({literal}): caller must be Safe under trusted declaration"
        );

        // 3. Undeclared W4-only derivation also certifies a non-store caller.
        let simple_body = format!(
            r#"
static inline char *_mk_event_backend(void)
{{
    return "{literal}";
}}

char *mk_event_backend(void)
{{
    return _mk_event_backend();
}}

int caller_simple(void)
{{
    char *name = mk_event_backend();
    return name != (void *)0 ? 1 : 0;
}}
"#
        );
        let undeclared_summary = analyse(&undeclared_contracts(), &simple_body, "caller_simple");
        assert_eq!(
            function(&undeclared_summary, "caller_simple").status,
            AnalysisStatus::Safe,
            "{backend_file} ({literal}): caller must be Safe under W4 derivation"
        );
    }
}

#[test]
fn heap_allocating_backend_arm_fails_closed_under_all_declaration_modes() {
    if !clang_available() {
        return;
    }

    let body = r#"
static inline char *_mk_event_backend(void)
{
    char *p = q_alloc(16);
    return p;
}

char *mk_event_backend(void)
{
    return _mk_event_backend();
}

int caller_discard_backend(struct mk_backend_ctx *ctx)
{
    char *name = mk_event_backend();
    ctx->backend = mk_event_backend();
    return name != (void *)0 ? 1 : 0;
}
"#;

    // 1. Body-checked specification: `mk_event_backend` returns Owned, not None,
    //    so the specification is withdrawn and neither `mk_event_backend` nor its
    //    caller may certify Safe.
    let checked = analyse(&body_checked_contracts(), body, "caller_discard_backend");
    assert_ne!(
        function(&checked, "mk_event_backend").status,
        AnalysisStatus::Safe,
        "heap-allocating backend arm must withdraw body-checked resource_return_none()"
    );
    assert_ne!(
        function(&checked, "caller_discard_backend").status,
        AnalysisStatus::Safe,
        "caller of heap-allocating backend arm must never certify Safe"
    );

    // 2. Trusted declaration without `resource_body_checked`: ModeGate detects
    //    `ResultCustodyContradiction` and withdraws `mk_event_backend` so both
    //    `mk_event_backend` and its caller fail closed (`Unknown`).
    let source = format!("{BASE_C_DECLS}{body}\n");
    let trusted = trusted_contracts();
    let census = declared_mode_census(&source, &trusted);
    assert_eq!(
        census
            .iter()
            .find(|r| r.function == "mk_event_backend")
            .map(|r| r.outcome),
        Some(ModeOutcome::Contradicted(
            ModeRefusal::ResultCustodyContradiction
        )),
        "heap-allocating backend arm must trigger ResultCustodyContradiction"
    );
    let trusted_summary = analyse(&trusted, body, "caller_discard_backend");
    assert_eq!(
        function(&trusted_summary, "mk_event_backend").status,
        AnalysisStatus::Unknown,
        "contradicted mk_event_backend must be Unknown"
    );
    assert_eq!(
        function(&trusted_summary, "caller_discard_backend").status,
        AnalysisStatus::Unknown,
        "caller of mode-withdrawn mk_event_backend must fail closed to Unknown"
    );

    // 3. Undeclared W4-only: W4 infers Owned for `_mk_event_backend` and
    //    `mk_event_backend`, so a caller discarding the result leaks (`Unsafe`).
    let leak_body = r#"
static inline char *_mk_event_backend(void)
{
    char *p = q_alloc(16);
    return p;
}

char *mk_event_backend(void)
{
    return _mk_event_backend();
}

int caller_leaks_heap_backend(void)
{
    char *name = mk_event_backend();
    return name != (void *)0 ? 1 : 0;
}
"#;
    let undeclared = analyse(
        &undeclared_contracts(),
        leak_body,
        "caller_leaks_heap_backend",
    );
    assert_eq!(
        function(&undeclared, "caller_leaks_heap_backend").status,
        AnalysisStatus::Unsafe,
        "discarding a heap-allocating backend arm under W4 must be caught as Unsafe"
    );
}

#[test]
fn unmodeled_backend_arm_fails_closed_for_checked_spec_and_undeclared() {
    if !clang_available() {
        return;
    }

    let body = r#"
char *unknown_backend_query(void);

static inline char *_mk_event_backend(void)
{
    return unknown_backend_query();
}

char *mk_event_backend(void)
{
    return _mk_event_backend();
}

int caller_unmodeled_arm(struct mk_backend_ctx *ctx)
{
    char *name = mk_event_backend();
    ctx->backend = mk_event_backend();
    return name != (void *)0 ? 1 : 0;
}
"#;

    // 1. Body-checked specification withdraws (`NotEstablished`) and fails
    //    closed to Unknown at both `mk_event_backend` and the caller.
    let checked = analyse(&body_checked_contracts(), body, "caller_unmodeled_arm");
    assert_eq!(
        function(&checked, "mk_event_backend").status,
        AnalysisStatus::Unknown,
        "unmodeled backend arm must withdraw body-checked mk_event_backend"
    );
    assert_eq!(
        function(&checked, "caller_unmodeled_arm").status,
        AnalysisStatus::Unknown,
        "caller of unmodeled backend arm must fail closed to Unknown"
    );

    // 2. Undeclared W4-only also fails closed to Unknown.
    let undeclared = analyse(&undeclared_contracts(), body, "caller_unmodeled_arm");
    assert_eq!(
        function(&undeclared, "caller_unmodeled_arm").status,
        AnalysisStatus::Unknown,
        "undeclared caller of unmodeled backend arm must fail closed to Unknown"
    );
}

#[test]
fn external_inline_backend_arm_fails_closed_under_body_checked_spec() {
    if !clang_available() {
        return;
    }

    let body = r#"
inline char *_mk_event_backend(void)
{
    return "epoll";
}

char *mk_event_backend(void)
{
    return _mk_event_backend();
}

int caller_external_inline(void)
{
    char *name = mk_event_backend();
    return name != (void *)0 ? 1 : 0;
}
"#;

    let checked = analyse(&body_checked_both_contracts(), body, "caller_external_inline");
    assert_eq!(
        function(&checked, "_mk_event_backend").status,
        AnalysisStatus::Unknown,
        "non-static inline _mk_event_backend must be withdrawn (ExternalInline)"
    );
    assert_eq!(
        function(&checked, "caller_external_inline").status,
        AnalysisStatus::Unknown,
        "caller reaching non-static inline _mk_event_backend must fail closed to Unknown"
    );
}

#[test]
fn caller_custody_misuse_with_static_backend_result_never_certifies_safe() {
    if !clang_available() {
        return;
    }

    let contracts = body_checked_contracts();

    // 1. Freeing the static string returned by `mk_event_backend()` must never
    //    certify Safe.
    let free_static = r#"
static inline char *_mk_event_backend(void)
{
    return "epoll";
}

char *mk_event_backend(void)
{
    return _mk_event_backend();
}

int caller_frees_static_backend(void)
{
    char *name = mk_event_backend();
    q_free(name);
    return 0;
}
"#;
    let free_summary = analyse(&contracts, free_static, "caller_frees_static_backend");
    assert_ne!(
        function(&free_summary, "caller_frees_static_backend").status,
        AnalysisStatus::Safe,
        "freeing the static result of mk_event_backend() must never certify Safe"
    );

    // 2. Calling `mk_event_backend()` must never mask a leak of an unrelated
    //    owned allocation.
    let leak_other = r#"
static inline char *_mk_event_backend(void)
{
    return "libevent";
}

char *mk_event_backend(void)
{
    return _mk_event_backend();
}

int caller_leaks_unrelated_buf(void)
{
    void *buf = q_alloc(64);
    if (!buf) {
        return -1;
    }
    char *name = mk_event_backend();
    return name != (void *)0 ? 1 : 0;
}
"#;
    let leak_summary = analyse(&contracts, leak_other, "caller_leaks_unrelated_buf");
    assert_eq!(
        function(&leak_summary, "caller_leaks_unrelated_buf").status,
        AnalysisStatus::Unsafe,
        "calling mk_event_backend() must never mask a caller's leaked allocation"
    );

    // 3. Overwriting a tracked heap pointer with `mk_event_backend()` must
    //    never certify Safe.
    let overwrite_tracked = r#"
static inline char *_mk_event_backend(void)
{
    return "poll";
}

char *mk_event_backend(void)
{
    return _mk_event_backend();
}

int caller_overwrites_tracked_slot(void)
{
    struct mk_backend_ctx ctx;
    ctx.backend = q_alloc(16);
    if (!ctx.backend) {
        return -1;
    }
    ctx.backend = mk_event_backend();
    return 0;
}
"#;
    let overwrite_summary = analyse(
        &contracts,
        overwrite_tracked,
        "caller_overwrites_tracked_slot",
    );
    assert_ne!(
        function(&overwrite_summary, "caller_overwrites_tracked_slot").status,
        AnalysisStatus::Safe,
        "overwriting a tracked heap slot with mk_event_backend() must never certify Safe"
    );
}
