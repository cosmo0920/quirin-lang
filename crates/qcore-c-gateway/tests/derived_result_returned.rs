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

//! Card W43-RESULT-ALIAS-RETURNED — inferred derived-result summaries.
//!
//! A body whose every exit returns either NULL or a pointer derived from one
//! borrowed formal gets the summary a `resource_return_alias` /
//! `resource_return_interior` declaration would have stated, validated against
//! a fresh analysis of the body. Callers apply it through the unchanged
//! W43-LIBC-RESULT-ALIAS rules. Every refused shape the card names has a test
//! below that pins both the wrapper's missing summary and its caller's
//! resulting `call to uncontracted function` refusal.
//!
//! The fixtures use the generic `d_*` surface of `derived_result.rs`
//! (`fixtures/contracts/derived_result_generic.qcore`): `Safe` here is `Safe`
//! over synthetic trusted test assumptions and promotes nothing.
//!
//! Cards **MAY-ALIAS-SCALAR-POINTEE** and **SCALAR-POINTEE-COMBINED** (rule 5f)
//! add `unknown_alias:READ/RELEASED` to the expectations below where a scalar
//! pointer is read after a release of another that may denote its object. Each
//! verdict is the one it had, on the diagnostics it had.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, ContractTrust, DerivedExtent, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, ResourceFunctionContract, ResourceParameterMode, ResourceReturnMode,
    UnrestrictedLegacyResult, analyze_unrestricted_c11, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = include_str!("fixtures/contracts/derived_result_generic.qv");

const DECLARATIONS: &str = "\
char *d_alloc(__SIZE_TYPE__ n); \
void d_free(void *p); \
void d_consume(void *p); \
__SIZE_TYPE__ d_len(const char *s); \
char *d_chr(const char *s, int c); \
void *d_copy(void *restrict dst, const void *restrict src, __SIZE_TYPE__ n);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "derived_result_generic.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the derived-result fixture loads")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent derived-result test: {reason}");
            false
        }
    }
}

fn analyze(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{DECLARATIONS} {body}");
    analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "w",
        &contracts(),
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
        LegacyDiagnosticKind::KindMismatchedRelease { .. } => "invalid_release".to_owned(),
        LegacyDiagnosticKind::UseAfterClose { .. } => "use_after_release".to_owned(),
        LegacyDiagnosticKind::CountedUser { .. } => "counted_user".to_owned(),
        LegacyDiagnosticKind::Unsupported { description } => format!("unsupported:{description}"),
        LegacyDiagnosticKind::SummaryConflict { .. } => "summary_conflict".to_owned(),
    }
}

/// The status and the complete, sorted, de-duplicated diagnostic vector of
/// `function` within the analysis of `body`.
fn function_outcome(result: &UnrestrictedLegacyResult, function: &str) -> (String, Vec<String>) {
    let summary = program(result)
        .functions
        .get(function)
        .unwrap_or_else(|| panic!("missing function `{function}`"));
    let mut keys = summary
        .diagnostics
        .iter()
        .map(|diagnostic| key(&diagnostic.kind))
        .collect::<Vec<_>>();
    keys.sort();
    keys.dedup();
    (format!("{:?}", summary.status), keys)
}

fn unit_status(result: &UnrestrictedLegacyResult) -> &'static str {
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(certificate)
                .expect("a Safe result carries a certificate that rechecks");
            "Safe"
        }
        UnrestrictedLegacyResult::Unsafe(_) => "Unsafe",
        UnrestrictedLegacyResult::Unknown { .. } => "Unknown",
    }
}

/// Assert each listed function's status and complete diagnostic vector.
fn expect(label: &str, body: &str, unit: &str, functions: &[(&str, &str, &[&str])]) {
    let result = analyze(body);
    assert_eq!(unit_status(&result), unit, "{label}: unit status\n{body}");
    for (function, status, vector) in functions {
        let (measured, keys) = function_outcome(&result, function);
        assert_eq!(
            (
                measured.as_str(),
                keys.iter().map(String::as_str).collect::<Vec<_>>()
            ),
            (*status, vector.to_vec()),
            "{label}: `{function}`\n{body}"
        );
    }
}

/// The inferred summaries a fully `Safe` unit's certificate carries.
fn certified_summaries(body: &str) -> BTreeMap<String, ResourceFunctionContract> {
    let result = analyze(body);
    let UnrestrictedLegacyResult::Safe(certificate) = &result else {
        panic!("expected a Safe unit, got {}\n{body}", unit_status(&result));
    };
    check_legacy_safety_certificate(certificate).expect("the certificate rechecks");
    certificate
        .summaries
        .iter()
        .inspect(|record| assert_eq!(record.trust, ContractTrust::InferredValidated))
        .map(|record| (record.function.clone(), record.contract.clone()))
        .collect()
}

fn derived(
    parameters: usize,
    parameter: usize,
    extent: DerivedExtent,
    nullable: bool,
    const_dropped: bool,
) -> ResourceFunctionContract {
    ResourceFunctionContract::new(
        vec![ResourceParameterMode::Borrowed; parameters],
        ResourceReturnMode::Derived {
            parameter,
            extent,
            nullable,
            const_dropped,
        },
    )
}

const UNCONTRACTED: &str = "unsupported:call to uncontracted function";

// -- Admitted shapes -----------------------------------------------------------

#[test]
fn an_exact_wrapper_gets_an_exact_summary_and_certifies() {
    if !clang_available() {
        return;
    }
    // `XXH_memcpy`'s shape.
    let summaries = certified_summaries(
        "void *wcopy(void *dest, const void *src, unsigned long size) \
         { return d_copy(dest, src, size); } \
         void w(void) { char *b; b = d_alloc(8); wcopy(b, \"x\", 1); d_free(b); }",
    );
    assert_eq!(
        summaries.get("wcopy"),
        Some(&derived(3, 0, DerivedExtent::Exact, false, false))
    );
}

#[test]
fn a_null_guarded_interior_wrapper_gets_a_nullable_summary() {
    if !clang_available() {
        return;
    }
    // `mk_string_casestr`'s shape: a null-constant exit beside the derived one.
    // Card W43-DERIVED-SUMMARY-CONST-DROPPED-FROM-CHAIN: `wfind`'s own formal
    // is mutable `char *`, so `const_dropped` is `false` despite `d_chr`.
    let summaries = certified_summaries(
        "char *wfind(char *heystack, char *needle) \
         { if (!heystack || !needle) { return ((void *)0); } return d_chr(heystack, 58); } \
         void w(char *s) { char *p; p = wfind(s, s); if (p) { d_len(p); } }",
    );
    assert_eq!(
        summaries.get("wfind"),
        Some(&derived(2, 0, DerivedExtent::Interior, true, false))
    );
}

#[test]
fn a_derived_pointer_returned_through_a_name_is_admitted() {
    if !clang_available() {
        return;
    }
    let summaries = certified_summaries(
        "char *wname(const char *s) { char *p; p = d_chr(s, 58); return p; } \
         void w(const char *s) { char *p; p = wname(s); d_len(p); }",
    );
    assert_eq!(
        summaries.get("wname"),
        Some(&derived(1, 0, DerivedExtent::Interior, true, true))
    );
}

#[test]
fn the_base_may_be_any_formal_and_other_formals_keep_their_modes() {
    if !clang_available() {
        return;
    }
    // The base is the second formal; the first is released by the body and
    // keeps the `Released` mode the ordinary search reads off it.
    let summaries = certified_summaries(
        "void *wsecond(char *gone, void *dest) { d_free(gone); return d_copy(dest, \"x\", 1); } \
         void w(void) { char *a; char *b; a = d_alloc(8); b = d_alloc(8); \
         wsecond(a, b); d_free(b); }",
    );
    assert_eq!(
        summaries.get("wsecond"),
        Some(&ResourceFunctionContract::new(
            [
                ResourceParameterMode::Released { nullable: false },
                ResourceParameterMode::Borrowed,
            ],
            ResourceReturnMode::Derived {
                parameter: 1,
                extent: DerivedExtent::Exact,
                nullable: false,
                const_dropped: false,
            },
        ))
    );
}

#[test]
fn wrappers_compose_and_an_interior_step_makes_the_chain_interior() {
    if !clang_available() {
        return;
    }
    let summaries = certified_summaries(
        "void *wcopy(void *dest, const void *src, unsigned long size) \
         { return d_copy(dest, src, size); } \
         void *wcopy2(void *dest) { return wcopy(dest, \"x\", 1); } \
         void w(const char *s) { d_len(s); }",
    );
    assert_eq!(
        summaries.get("wcopy2"),
        Some(&derived(1, 0, DerivedExtent::Exact, false, false))
    );
    let summaries = certified_summaries(
        "void *wcopy(void *dest, const void *src, unsigned long size) \
         { return d_copy(dest, src, size); } \
         char *wscan(char *s) { char *p; p = wcopy(s, \"x\", 1); return d_chr(p, 58); } \
         void w(const char *s) { d_len(s); }",
    );
    assert_eq!(
        summaries.get("wscan"),
        Some(&derived(1, 0, DerivedExtent::Interior, true, false))
    );
}

#[test]
fn an_offset_base_is_an_interior_pointer_not_an_exact_alias() {
    if !clang_available() {
        return;
    }
    // `memcpy(p + 1, …)` returns `p + 1`, which is not `p`.
    let summaries = certified_summaries(
        "void *woff(char *dest) { return d_copy(dest + 1, \"x\", 1); } \
         void w(const char *s) { d_len(s); }",
    );
    assert_eq!(
        summaries.get("woff"),
        Some(&derived(1, 0, DerivedExtent::Interior, false, false))
    );
}

// -- Callers apply the summary exactly as a declaration --------------------------

/// The caller `w` gets exactly the status and diagnostic vector through the
/// wrapper that it gets from the declared derived callee directly, and the
/// wrapper itself certifies. `call` is spelled with `$` for the callee.
fn parity(
    label: &str,
    wrapper: &str,
    name: &str,
    direct: &str,
    caller: &str,
) -> (String, Vec<String>) {
    let through = analyze(&format!("{wrapper} {}", caller.replace('$', name)));
    let declared = analyze(&caller.replace('$', direct));
    let (status, keys) = function_outcome(&through, name);
    assert_eq!(
        (status.as_str(), keys.len()),
        ("Safe", 0),
        "{label}: `{name}`"
    );
    let measured = function_outcome(&through, "w");
    assert_eq!(
        measured,
        function_outcome(&declared, "w"),
        "{label}: the wrapper must be applied exactly as `{direct}`"
    );
    assert_eq!(
        unit_status(&through),
        unit_status(&declared),
        "{label}: unit"
    );
    measured
}

const WCOPY: &str = "void *wcopy(void *dst, const void *src, unsigned long n) \
                     { return d_copy(dst, src, n); }";
const WCHR: &str = "char *wchr(const char *s, int c) { if (!s) { return 0; } return d_chr(s, c); }";

#[test]
fn a_wrapper_result_used_after_its_base_is_released_is_the_same_candidate() {
    if !clang_available() {
        return;
    }
    let exact = parity(
        "exact",
        WCOPY,
        "wcopy",
        "d_copy",
        "void w(void) { char *b; char *q; b = d_alloc(8); q = $(b, \"x\", 1); \
         d_free(b); d_len(q); }",
    );
    assert_eq!(exact.0, "Unsafe");
    assert!(exact.1.contains(&"use_after_release".to_owned()));
    let interior = parity(
        "interior",
        WCHR,
        "wchr",
        "d_chr",
        "void w(void) { char *b; char *p; b = d_alloc(8); p = $(b, 58); \
         d_free(b); d_len(p); }",
    );
    assert_eq!(
        interior,
        (
            "Unsafe".to_owned(),
            vec![
                "unknown_alias:p/b".to_owned(),
                "use_after_release".to_owned()
            ]
        )
    );
}

#[test]
fn releasing_an_interior_wrapper_result_is_the_same_candidate() {
    if !clang_available() {
        return;
    }
    let measured = parity(
        "free(wchr(b)) then free(b)",
        WCHR,
        "wchr",
        "d_chr",
        "void w(void) { char *b; char *p; b = d_alloc(8); p = $(b, 58); \
         d_free(p); d_free(b); }",
    );
    assert_eq!(
        measured,
        ("Unsafe".to_owned(), vec!["invalid_release".to_owned()])
    );
}

#[test]
fn releasing_an_exact_wrapper_result_is_refused_not_credited() {
    if !clang_available() {
        return;
    }
    // W43-RESULT-ALIAS-EXACT-RELEASE stays refused: the base carries an
    // unresolved effect, so no leak is claimed and nothing is credited.
    let measured = parity(
        "free(wcopy(b, …))",
        WCOPY,
        "wcopy",
        "d_copy",
        "void w(void) { char *b; char *q; b = d_alloc(8); q = $(b, \"x\", 1); d_free(q); }",
    );
    assert_eq!(
        measured,
        ("Unknown".to_owned(), vec!["unknown_alias:q".to_owned()])
    );
}

#[test]
fn the_base_stays_the_callers_to_release() {
    if !clang_available() {
        return;
    }
    // The summary discharges nothing: releasing the base once certifies, and
    // forgetting it is a leak.
    let released = parity(
        "the base released once after the wrapper",
        WCOPY,
        "wcopy",
        "d_copy",
        "void w(void) { char *b; char *q; b = d_alloc(8); q = $(b, \"x\", 1); \
         d_len(q); d_free(b); }",
    );
    assert_eq!(released, ("Safe".to_owned(), Vec::new()));
    let leaked = parity(
        "the base never released",
        WCOPY,
        "wcopy",
        "d_copy",
        "void w(void) { char *b; char *q; b = d_alloc(8); q = $(b, \"x\", 1); d_len(q); }",
    );
    assert_eq!(leaked, ("Unsafe".to_owned(), vec!["leak".to_owned()]));
    let null_tested = parity(
        "a null test of the interior result narrows only it",
        WCHR,
        "wchr",
        "d_chr",
        "void w(void) { char *b; char *p; b = d_alloc(8); p = $(b, 58); \
         if (!p) { return; } d_free(b); }",
    );
    assert_eq!(null_tested, ("Unsafe".to_owned(), vec!["leak".to_owned()]));
}

// -- Refused shapes ------------------------------------------------------------

/// The wrapper keeps exactly its pre-card refusal vector (the ordinary
/// contract-free analysis) and its caller sees an uncontracted call.
fn refused(label: &str, wrapper: &str, name: &str, call: &str, wrapper_vector: &[&str]) {
    let body = format!("{wrapper} void w(char *s) {{ char *p; p = {call}; d_len(p); }}");
    let result = analyze(&body);
    let (status, keys) = function_outcome(&result, name);
    assert_ne!(status, "Safe", "{label}: `{name}` must not certify\n{body}");
    assert_eq!(
        keys.iter().map(String::as_str).collect::<Vec<_>>(),
        wrapper_vector.to_vec(),
        "{label}: `{name}`\n{body}"
    );
    let (status, keys) = function_outcome(&result, "w");
    assert_eq!(status, "Unknown", "{label}: caller\n{body}");
    assert!(
        keys.iter()
            .any(|key| key.starts_with(UNCONTRACTED) && key.contains(name)),
        "{label}: the caller must see an uncontracted call, got {keys:?}\n{body}"
    );
}

const RETURN_REFUSAL: &str =
    "unsupported:unmodeled call, aggregate or indirect access in return expression";

#[test]
fn mixed_exits_are_refused() {
    if !clang_available() {
        return;
    }
    refused(
        "a fresh resource on one path",
        "char *wmix(char *d) { if (!d) { return d_alloc(8); } return d_copy(d, \"x\", 1); }",
        "wmix",
        "wmix(s)",
        &[RETURN_REFUSAL],
    );
    refused(
        "an untracked pointer on one path",
        "char *g; char *wmix(char *d) { if (!d) { return g; } return d_copy(d, \"x\", 1); }",
        "wmix",
        "wmix(s)",
        &[RETURN_REFUSAL],
    );
    refused(
        "an offset of the formal on one path",
        "char *wmix(char *d, int n) { if (n) { return d + 1; } return d_copy(d, \"x\", 1); }",
        "wmix",
        "wmix(s, 1)",
        &[RETURN_REFUSAL],
    );
    refused(
        "different formals on different paths",
        "char *wmix(char *d, char *e) { if (!e) { return d_copy(d, \"x\", 1); } \
         return d_copy(e, \"x\", 1); }",
        "wmix",
        "wmix(s, s)",
        &[RETURN_REFUSAL],
    );
}

#[test]
fn a_result_derived_from_a_formal_the_body_releases_consumes_or_returns_is_refused() {
    if !clang_available() {
        return;
    }
    refused(
        "released base",
        "char *wrel(char *d) { char *p; p = d_chr(d, 58); d_free(d); return p; }",
        "wrel",
        "wrel(s)",
        &["unknown_alias:d", "unknown_alias:p"],
    );
    refused(
        "consumed base",
        "char *wrel(char *d) { char *p; p = d_chr(d, 58); d_consume(d); return p; }",
        "wrel",
        "wrel(s)",
        &["unknown_alias:d", "unknown_alias:p"],
    );
    refused(
        "released on a path that returns NULL",
        "char *wrel(char *d, int n) { if (n) { d_free(d); return 0; } \
         return d_copy(d, \"x\", 1); }",
        "wrel",
        "wrel(s, 1)",
        &["unknown_alias:d", RETURN_REFUSAL],
    );
}

#[test]
fn a_result_derived_from_a_non_formal_base_is_refused() {
    if !clang_available() {
        return;
    }
    refused(
        "a local resource",
        "char *wlocal(char *d) { char *b; b = d_alloc(8); d_len(d); return d_copy(b, \"x\", 1); }",
        "wlocal",
        "wlocal(s)",
        // Card W44-LEAK-PIN-AUDIT: the refused return hands `b` to `d_copy`,
        // so the leak it used to accuse is withdrawn (still non-`Safe`).
        &[RETURN_REFUSAL],
    );
    refused(
        "a string literal",
        "char *wlit(char *d) { d_len(d); return d_chr(\"abc\", 58); }",
        "wlit",
        "wlit(s)",
        &[RETURN_REFUSAL],
    );
}

#[test]
fn a_derivation_through_a_mutated_local_copy_is_refused() {
    if !clang_available() {
        return;
    }
    // Integration of W43-INDEX-TRAVERSAL: a copy stepped forward by a literal
    // amount is an interior pointer strictly after the formal's start, so the
    // wrapper now publishes an interior derived result and its caller, which
    // only reads through it, certifies. Before traversal the copy's binding
    // was dropped and the wrapper was refused.
    for (label, wrapper) in [
        (
            "a copy offset forward in place",
            "char *wmut(char *d) { char *q; q = d; q = q + 1; return d_copy(q, \"x\", 1); }",
        ),
        (
            "a copy incremented",
            "char *wmut(char *d) { char *q; q = d; q++; return d_copy(q, \"x\", 1); }",
        ),
    ] {
        let body = format!(
            "{wrapper} void w(char *s) {{ char *p; p = wmut(s); d_len(p); }} \
             void x(void) {{ char *b; char *p; b = d_alloc(8); p = wmut(b); d_free(p); d_free(b); }}"
        );
        let result = analyze(&body);
        assert_eq!(
            function_outcome(&result, "wmut"),
            ("Safe".to_owned(), vec![]),
            "{label}\n{body}"
        );
        assert_eq!(
            function_outcome(&result, "w"),
            ("Safe".to_owned(), vec![]),
            "{label}\n{body}"
        );
        // Releasing `b + 1` is not a release of `b`: an invalid-release candidate.
        assert_eq!(
            function_outcome(&result, "x"),
            ("Unsafe".to_owned(), vec!["invalid_release".to_owned()]),
            "{label}\n{body}"
        );
    }
    // A copy that may be stepped back to the formal's start is never published
    // as derived, so the wrapper keeps a refusal and its caller sees an
    // uncontracted call.
    for (label, wrapper) in [
        (
            "a copy offset backward in place",
            "char *wmut(char *d) { char *q; q = d; q = q - 1; return d_copy(q, \"x\", 1); }",
        ),
        (
            "a copy decremented",
            "char *wmut(char *d) { char *q; q = d; q--; return d_copy(q, \"x\", 1); }",
        ),
    ] {
        refused(
            label,
            wrapper,
            "wmut",
            "wmut(s)",
            // Card W43-INDEX-TRAVERSAL-FORMAL-COPY: the copy of the formal is
            // read, so `d` itself is no longer an unknown alias; the return
            // keeps its refusal and the caller sees an uncontracted call.
            &[RETURN_REFUSAL],
        );
    }
}

// -- The offset base -------------------------------------------------------------

#[test]
fn an_offset_over_a_tracked_resource_never_reaches_the_derived_rule() {
    if !clang_available() {
        return;
    }
    // The interior reading of `place ± offset` (card W43-RESULT-ALIAS-RETURNED)
    // is reachable only over a base this projection does not track — a
    // borrowed formal, which is exactly the inference case
    // (`an_offset_base_is_an_interior_pointer_not_an_exact_alias`). Over a
    // tracked resource the pre-existing borrowed-expression gate refuses the
    // call first, so the reading moves no verdict there.
    expect(
        "free(memcpy(b + 1, ...)) then free(b)",
        "void w(void) { char *b; char *q; b = d_alloc(8); q = d_copy(b + 1, \"x\", 1); \
         d_free(q); d_free(b); }",
        "Unknown",
        &[(
            "w",
            "Unknown",
            &[
                "unknown_alias:b/q",
                "unknown_alias:q",
                "unsupported:call has an unmodeled formal address or borrowed expression",
            ],
        )],
    );
}

// Rule 36: these use the same synthetic trusted fixture contracts as above.
#[test]
fn exact_original_formals_publish_checked_borrow_relations() {
    if !clang_available() {
        return;
    }
    for (definition, call, count, parameter, nullable) in [
        (
            "char *identity(char *p) { return p; }",
            "identity(p)",
            1,
            0,
            false,
        ),
        (
            "char *identity(char *p) { if (!p) return 0; return p; }",
            "identity(p)",
            1,
            0,
            true,
        ),
        (
            "char *identity(int n, char *p) { return p; }",
            "identity(1,p)",
            2,
            1,
            false,
        ),
        (
            "const char *identity(const char *p) { return p; }",
            "identity(p)",
            1,
            0,
            false,
        ),
        (
            "char *identity(char *const p) { return p; }",
            "identity(p)",
            1,
            0,
            false,
        ),
        (
            "char *identity(char *p) { d_copy(p,\"x\",1); return p; }",
            "identity(p)",
            1,
            0,
            false,
        ),
        (
            "char *identity(char *p,int n) { if(n) return p; return d_copy(p,\"x\",1); }",
            "identity(p,1)",
            2,
            0,
            false,
        ),
        (
            "char *identity(char *p,int n) { if(n) return p; return p; }",
            "identity(p,1)",
            2,
            0,
            false,
        ),
    ] {
        let body = format!(
            "{definition} void w(void) {{ char *p=d_alloc(8); if(!p)return; const char *q={call}; if(q) d_len(q); d_free(p); }}"
        );
        let summaries = certified_summaries(&body);
        assert_eq!(
            summaries.get("identity"),
            Some(&derived(
                count,
                parameter,
                DerivedExtent::Exact,
                nullable,
                false
            )),
            "{definition}"
        );
    }
}

#[test]
fn exact_formal_results_keep_caller_lifetime_and_allocation_obligations() {
    if !clang_available() {
        return;
    }
    let helper = "char *identity(char *p) { return p; }";
    for (caller, required) in [
        (
            "void w(void) { char*p=d_alloc(8); if(!p)return; identity(p); }",
            "leak",
        ),
        (
            "void w(void) { char*p=d_alloc(8); if(!p)return; char*q=identity(p); d_free(p); d_len(q); }",
            "use_after_release",
        ),
        (
            "void w(void) { char*p=d_alloc(8); if(!p)return; char*q=identity(p); d_free(q); }",
            "unknown_alias:q",
        ),
    ] {
        let result = analyze(&format!("{helper} {caller}"));
        let (status, diagnostics) = function_outcome(&result, "w");
        assert_ne!(status, "Safe");
        assert!(
            diagnostics.iter().any(|d| d == required),
            "{caller}: {diagnostics:?}"
        );
    }
}

#[test]
fn unproved_effects_and_rebound_or_shadowed_formals_do_not_certify() {
    if !clang_available() {
        return;
    }
    for definition in [
        "char *identity(char*p,char*q) { p=q; return p; }",
        "char *identity(char*p,char*q) { p=p; return p; }",
        "char *identity(char*p,char*q) { { char *p=q; return p; } }",
        "char *identity(char*p,char*q) { { enum { p=0 }; return p; } }",
        "char *identity(char*p,char*q) { d_free(p); return p; }",
        "char *identity(char*p,char*q) { d_consume(p); return p; }",
        "void mystery(void); char *identity(char*p,char*q) { mystery(); return p; }",
        "char *identity(char*p,char*q) { char*x=d_alloc(8); return p; }",
        "struct metric { char *value; }; char *identity(char*p,struct metric*q) { q->value=d_alloc(8); return p; }",
    ] {
        let body = format!("{definition} void w(char*p) {{ char*q=identity(p,0); d_len(q); }}");
        let result = analyze(&body);
        assert_ne!(function_outcome(&result, "w").0, "Safe", "{definition}");
    }
}

#[test]
fn older_assigned_derived_route_keeps_its_summary() {
    if !clang_available() {
        return;
    }
    let summaries = certified_summaries(
        "char *identity(char*p) { p=d_copy(p,\"x\",1); return p; } void w(void) {}",
    );
    assert_eq!(
        summaries.get("identity"),
        Some(&derived(1, 0, DerivedExtent::Exact, false, false))
    );
}

#[test]
fn exact_summary_does_not_turn_a_null_actual_into_a_nonnull_result() {
    if !clang_available() {
        return;
    }
    let summaries = certified_summaries("char *identity(char*p) { return p; } void w(void) {}");
    let mut environment = contracts();
    environment.insert_contract("identity", summaries["identity"].clone());
    let source = "char *identity(char*p) { return p; } int w(void) { char*p=identity((char*)0); return *p; }";
    let report = qcore_c_gateway::null_deref::analyze_null_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        &["identity".into(), "w".into()],
        &environment,
        &qcore_contract::bounds_contract::BoundsContracts::default(),
    )
    .unwrap();
    let caller = report.functions.iter().find(|r| r.function == "w").unwrap();
    assert_ne!(caller.verdict, "Safe", "{caller:?}");
    assert!(
        !report
            .functions
            .iter()
            .find(|r| r.function == "identity")
            .unwrap()
            .returns_non_null
    );
}

#[test]
fn exact_formal_certificate_replay_rejects_a_wrong_parameter_record() {
    if !clang_available() {
        return;
    }
    let result = analyze("char *identity(char*p) { return p; } void w(void) {}");
    let UnrestrictedLegacyResult::Safe(mut certificate) = result else {
        panic!("identity must certify")
    };
    check_legacy_safety_certificate(&certificate).unwrap();
    certificate
        .summaries
        .iter_mut()
        .find(|r| r.function == "identity")
        .unwrap()
        .contract
        .result = ResourceReturnMode::Derived {
        parameter: 1,
        extent: DerivedExtent::Exact,
        nullable: false,
        const_dropped: false,
    };
    assert!(check_legacy_safety_certificate(&certificate).is_err());
}

#[test]
fn returning_an_exact_borrow_of_a_fresh_allocation_is_not_an_owned_handoff() {
    if !clang_available() {
        return;
    }
    let result = analyze(
        "char *identity(char*p) { return p; } char *carrier(void) { char*p=d_alloc(8); if(!p)return 0; return identity(p); } void w(void) {}",
    );
    assert_ne!(function_outcome(&result, "carrier").0, "Safe");
}

#[test]
fn a_released_other_formal_cannot_revive_an_alias_when_actuals_coincide() {
    if !clang_available() {
        return;
    }
    let helper = "char *identity(char*p,char*q) { d_free(q); return p; }";
    let summaries = certified_summaries(&format!("{helper} void w(void) {{}}"));
    let contract = &summaries["identity"];
    assert_eq!(contract.parameters[0], ResourceParameterMode::Borrowed);
    assert!(matches!(
        contract.parameters[1],
        ResourceParameterMode::Released { .. }
    ));
    assert_eq!(
        contract.result,
        ResourceReturnMode::Derived {
            parameter: 0,
            extent: DerivedExtent::Exact,
            nullable: false,
            const_dropped: false
        }
    );
    let result = analyze(&format!(
        "{helper} void w(void) {{ char*p=d_alloc(8); if(!p)return; char*q=identity(p,p); d_len(q); }}"
    ));
    let (status, diagnostics) = function_outcome(&result, "w");
    assert_ne!(status, "Safe");
    assert!(
        diagnostics.iter().any(|d| d == "use_after_release"),
        "{diagnostics:?}"
    );
}

#[test]
fn an_unresolved_exact_alias_base_cannot_make_null_search_infeasible() {
    if !clang_available() {
        return;
    }
    let summaries = certified_summaries("char *identity(char*p) { return p; } void w(void) {}");
    let mut environment = contracts();
    environment.insert_contract("identity", summaries["identity"].clone());
    let source = "char*external(void); char*identity(char*p){return p;} int w(void){char*p=external();char*q=identity(p);return*q;}";
    let report = qcore_c_gateway::null_deref::analyze_null_c11(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        &["identity".into(), "w".into()],
        &environment,
        &qcore_contract::bounds_contract::BoundsContracts::default(),
    )
    .unwrap();
    let caller = report.functions.iter().find(|r| r.function == "w").unwrap();
    assert_ne!(caller.verdict, "Safe", "{caller:?}");
    assert!(
        caller.triage.iter().all(|r| r.status != "infeasible"),
        "{caller:?}"
    );
}

/// Card R134-2 (gateway rule 114): a top-level `return (s != NULL) ? d_chr(s, 1) : NULL;`
/// desugars to `if (s != NULL) { return d_chr(s, 1); } else { return NULL; }` under
/// `build_derived_return_cfg`, inferring the same `Derived` summary as the
/// hand-desugared `if` form and preserving caller `use_after_release` detection;
/// a mixed-formal ternary `return c ? d_chr(a, 1) : d_chr(b, 1);` stays refused.
#[test]
fn rule_114_ternary_derived_matches_if_desugaring() {
    if !clang_available() {
        return;
    }
    let ternary_safe = "char *helper(char *s) { return (s != ((void *)0)) ? d_chr(s, 1) : ((void *)0); } \
         void w(void) { char *p = d_alloc(4); char *q = helper(p); d_free(p); }";
    let if_safe = "char *helper(char *s) { if (s != ((void *)0)) { return d_chr(s, 1); } else { return ((void *)0); } } \
         void w(void) { char *p = d_alloc(4); char *q = helper(p); d_free(p); }";
    let ternary_uaf = "char *helper(char *s) { return (s != ((void *)0)) ? d_chr(s, 1) : ((void *)0); } \
         void w(void) { char *p = d_alloc(4); char *q = helper(p); d_free(p); d_len(q); }";
    let if_uaf = "char *helper(char *s) { if (s != ((void *)0)) { return d_chr(s, 1); } else { return ((void *)0); } } \
         void w(void) { char *p = d_alloc(4); char *q = helper(p); d_free(p); d_len(q); }";

    let t_summaries = certified_summaries(ternary_safe);
    let i_summaries = certified_summaries(if_safe);
    let expected = ResourceFunctionContract::new(
        vec![ResourceParameterMode::Borrowed],
        ResourceReturnMode::Derived {
            parameter: 0,
            extent: DerivedExtent::Interior,
            nullable: true,
            const_dropped: false,
        },
    );
    assert_eq!(t_summaries.get("helper"), Some(&expected));
    assert_eq!(t_summaries.get("helper"), i_summaries.get("helper"));

    let t_result = analyze(ternary_uaf);
    let i_result = analyze(if_uaf);
    let (t_status, t_keys) = function_outcome(&t_result, "w");
    let (i_status, i_keys) = function_outcome(&i_result, "w");
    assert_eq!(t_status, i_status);
    assert_eq!(t_keys, i_keys);
    assert_ne!(t_status, "Safe");
    assert!(
        t_keys.iter().any(|d| d == "use_after_release"),
        "expected use_after_release, got {t_keys:?}"
    );

    // Negative control: returning pointers derived from two different formals
    // must still refuse summary publication, matching the hand-desugared `if`.
    let mixed = "char *helper(int c, char *a, char *b) { return c ? d_chr(a, 1) : d_chr(b, 1); } \
         void w(void) { char *a = d_alloc(4); char *b = d_alloc(4); char *q = helper(1, a, b); d_free(a); d_free(b); }";
    let mixed_result = analyze(mixed);
    let (mixed_status, mixed_keys) = function_outcome(&mixed_result, "w");
    assert_ne!(mixed_status, "Safe");
    assert!(
        mixed_keys
            .iter()
            .any(|d| d == "unsupported:call to uncontracted function `helper`"),
        "expected uncontracted helper refusal, got {mixed_keys:?}"
    );
}

/// Card R135-3 (gateway rule 119): derived pointer-member, decayed fixed-size
/// scalar array-member, 2-hop member chain, local-from-member, and non-null
/// `&local->field` returns certify and publish `Derived(Borrowed, nullable)`
/// summaries, while callers attempting to free the result are refused.
#[test]
fn rule_119_derived_member_array_decay_and_address_returns_certify() {
    if !clang_available() {
        return;
    }

    // 1. `flb_output_name` / `flb_input_name` shape: pointer member + fixed-size
    // scalar array member decay (`char name[64]`).
    let name_shape = "\
        struct ins { char *alias; char name[64]; }; \
        const char *get_name(struct ins *ins) { \
            if (ins->alias) { return ins->alias; } \
            return ins->name; \
        } \
        void w(struct ins *ins) { const char *n = get_name(ins); (void)n; }";
    let summaries = certified_summaries(name_shape);
    let expected_borrowed = ResourceFunctionContract::new(
        vec![ResourceParameterMode::Borrowed],
        ResourceReturnMode::Derived {
            parameter: 0,
            extent: DerivedExtent::Borrowed,
            nullable: true,
            const_dropped: false,
        },
    );
    assert_eq!(summaries.get("get_name"), Some(&expected_borrowed));
    let res = analyze(name_shape);
    assert_eq!(function_outcome(&res, "get_name").0, "Safe");
    assert_eq!(function_outcome(&res, "w").0, "Safe");

    // 2. `flb_input_event_loop_get` shape: `thi = ins->thi; return thi->evl;`
    // combined with 2-hop `return ins->config->evl;`.
    let evl_shape = "\
        struct evl { int fd; }; \
        struct thi { struct evl *evl; }; \
        struct cfg { struct evl *evl; }; \
        struct ins { int threaded; struct thi *thi; struct cfg *config; }; \
        struct evl *get_evl(struct ins *ins) { \
            struct thi *thi; \
            if (ins->threaded) { thi = ins->thi; return thi->evl; } \
            return ins->config->evl; \
        } \
        void w(struct ins *ins) { struct evl *e = get_evl(ins); (void)e; }";
    let evl_summaries = certified_summaries(evl_shape);
    assert_eq!(evl_summaries.get("get_evl"), Some(&expected_borrowed));
    let evl_res = analyze(evl_shape);
    assert_eq!(function_outcome(&evl_res, "get_evl").0, "Safe");

    // 3. `get_input_chunk_source_name` shape: cast member read into local +
    // 2-hop `chunk->st->name` + `Derived(Borrowed)` call on `ic->in`.
    let chunk_shape = "\
        struct stream { char *name; };\n\
        struct cio_chunk { struct stream *st; };\n\
        struct in_ins { char *alias; char name[64]; };\n\
        struct ic { int fs_backlog; void *chunk; struct in_ins *in; };\n\
        const char *in_name(struct in_ins *ins) {\n\
            if (ins->alias) { return ins->alias; }\n\
            return ins->name;\n\
        }\n\
        static const char *source_name(struct ic *ic) {\n\
            struct cio_chunk *chunk;\n\
            if (ic->fs_backlog && ic->chunk != ((void *)0)) {\n\
                chunk = (struct cio_chunk *) ic->chunk;\n\
                if (chunk->st != ((void *)0) && chunk->st->name != ((void *)0)) {\n\
                    return chunk->st->name;\n\
                }\n\
            }\n\
            return in_name(ic->in);\n\
        }\n\
        void w(struct ic *ic) { const char *s = source_name(ic); (void)s; }";
    let chunk_res = analyze(chunk_shape);
    assert_eq!(
        function_outcome(&chunk_res, "source_name"),
        ("Safe".to_owned(), vec![]),
        "source_name failed; in_name={:?}, w={:?}",
        function_outcome(&chunk_res, "in_name"),
        function_outcome(&chunk_res, "w"),
    );
    let chunk_summaries = certified_summaries(chunk_shape);
    assert_eq!(chunk_summaries.get("source_name"), Some(&expected_borrowed));

    // 4. `flb_input_collector_get_event` shape: non-null `Derived(Borrowed)`
    // local returned as `&collector->event`.
    let event_shape = "\
        struct ev { int fd; }; \
        struct coll { int id; struct ev event; }; \
        struct ins { struct coll *first; }; \
        static struct coll *get_coll(int id, struct ins *ins) { \
            if (id < 0) { return ((void *)0); } \
            return ins->first; \
        } \
        struct ev *get_event(int coll_id, struct ins *ins) { \
            struct coll *collector; \
            collector = get_coll(coll_id, ins); \
            if (collector == ((void *)0)) { return ((void *)0); } \
            return &collector->event; \
        } \
        void w(struct ins *ins) { struct ev *e = get_event(0, ins); (void)e; }";
    let event_summaries = certified_summaries(event_shape);
    let expected_param1 = ResourceFunctionContract::new(
        vec![
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Borrowed,
        ],
        ResourceReturnMode::Derived {
            parameter: 1,
            extent: DerivedExtent::Borrowed,
            nullable: true,
            const_dropped: false,
        },
    );
    assert_eq!(event_summaries.get("get_event"), Some(&expected_param1));
    let event_res = analyze(event_shape);
    assert_eq!(function_outcome(&event_res, "get_event").0, "Safe");
}

/// Card R135-3 (gateway rule 119): negative fail-closed controls.
/// - tracked local allocation (`p = d_alloc(...); return &p->x;` and `return p->alias;`);
/// - multi-formal return (`c ? a->alias : b->alias`);
/// - `&stack_local.x`;
/// - unguarded nullable `&local->event`;
/// - union member return;
/// - caller attempting `d_free(get_name(ins))` must be refused.
#[test]
fn rule_119_negative_controls_stay_refused() {
    if !clang_available() {
        return;
    }

    // 1. Tracked local allocation: returning `&p->x` must NOT certify `Safe`
    // and must NOT publish a summary (would hide a leak).
    let tracked_addr = "\
        struct box { int x; }; \
        int *leak_addr(void) { \
            struct box *p = (struct box *) d_alloc(8); \
            if (!p) { return ((void *)0); } \
            return &p->x; \
        } \
        void w(void) { int *q = leak_addr(); (void)q; }";
    let tracked_res = analyze(tracked_addr);
    assert_ne!(function_outcome(&tracked_res, "leak_addr").0, "Safe");
    assert_ne!(function_outcome(&tracked_res, "w").0, "Safe");

    // 2. Multi-formal ternary return `c ? a->name : b->name`: must refuse
    // (neither `Safe` nor any summary). Even for single-hop `a->alias` /
    // `b->alias`, rule 119 must never publish a `Derived` summary.
    let multi_formal_array = "\
        struct ins { char name[64]; }; \
        char *pick(int c, struct ins *a, struct ins *b) { \
            return c ? a->name : b->name; \
        } \
        void w(struct ins *a, struct ins *b) { char *p = pick(1, a, b); (void)p; }";
    let multi_res = analyze(multi_formal_array);
    assert_ne!(function_outcome(&multi_res, "pick").0, "Safe");
    assert_ne!(function_outcome(&multi_res, "w").0, "Safe");

    let multi_formal_ptr = "\
        struct ins { char *alias; }; \
        char *pick_ptr(int c, struct ins *a, struct ins *b) { \
            return c ? a->alias : b->alias; \
        } \
        void w(struct ins *a, struct ins *b) { char *p = pick_ptr(1, a, b); (void)p; }";
    let multi_ptr_summaries = certified_summaries(multi_formal_ptr);
    assert!(
        !matches!(
            multi_ptr_summaries.get("pick_ptr").map(|c| c.result),
            Some(ResourceReturnMode::Derived { .. })
        ),
        "multi-formal return must never publish a Derived summary: {:?}",
        multi_ptr_summaries.get("pick_ptr")
    );

    // 3. Stack-local member address `&local.x`: must refuse.
    let stack_addr = "\
        struct box { int x; }; \
        int *stack_ref(void) { \
            struct box local; \
            local.x = 1; \
            return &local.x; \
        } \
        void w(void) { int *q = stack_ref(); (void)q; }";
    let stack_res = analyze(stack_addr);
    assert_ne!(function_outcome(&stack_res, "stack_ref").0, "Safe");

    // 4. Unguarded nullable `&local->event`: must refuse.
    let unguarded_addr = "\
        struct ev { int fd; }; \
        struct coll { struct ev event; }; \
        struct ins { struct coll *first; }; \
        static struct coll *get_coll(struct ins *ins) { return ins->first; } \
        struct ev *unguarded(struct ins *ins) { \
            struct coll *c = get_coll(ins); \
            return &c->event; \
        } \
        void w(struct ins *ins) { struct ev *e = unguarded(ins); (void)e; }";
    let unguarded_res = analyze(unguarded_addr);
    assert_ne!(function_outcome(&unguarded_res, "unguarded").0, "Safe");

    // 5. Union member return: array-member decay must refuse (`Unknown`), and
    // pointer-member must never publish a `Derived` summary.
    let union_array_ret = "\
        union u { char name[64]; int n; }; \
        char *from_union_arr(union u *u) { return u->name; } \
        void w(union u *u) { char *p = from_union_arr(u); (void)p; }";
    let union_arr_res = analyze(union_array_ret);
    assert_ne!(function_outcome(&union_arr_res, "from_union_arr").0, "Safe");

    let union_ptr_ret = "\
        union u { char *p; int n; }; \
        char *from_union(union u *u) { return u->p; } \
        void w(union u *u) { char *p = from_union(u); (void)p; }";
    // Refused since W45-RETURN-POINTER-RESULT-READS (rule 10w amended), so no
    // summary of any kind is certified.
    let union_ptr_res = analyze(union_ptr_ret);
    assert_ne!(function_outcome(&union_ptr_res, "from_union").0, "Safe");
    assert_ne!(function_outcome(&union_ptr_res, "w").0, "Safe");

    // 6. Caller attempting to free the derived result must be refused / accused.
    let caller_frees = "\
        struct ins { char *alias; char name[64]; }; \
        char *get_name(struct ins *ins) { \
            if (ins->alias) { return ins->alias; } \
            return ins->name; \
        } \
        void w(void) { \
            struct ins *ins = (struct ins *) d_alloc(80); \
            if (!ins) { return; } \
            char *n = get_name(ins); \
            d_free(n); \
            d_free(ins); \
        }";
    let free_res = analyze(caller_frees);
    let (free_status, free_keys) = function_outcome(&free_res, "w");
    assert_ne!(
        free_status, "Safe",
        "freeing a derived member must be refused"
    );
    assert!(
        free_keys
            .iter()
            .any(|d| d == "invalid_release" || d.starts_with("unknown_alias:")),
        "expected invalid_release or unknown_alias, got {free_keys:?}"
    );
}

/// Card `AG3-RETURN-MEMBER-ADDRESS-DERIVED`: `return &p->f;`, `return &p->a[i];`,
/// and null-guarded ternary forms certify on the derived-return CFG and publish
/// `Derived(Borrowed, nullable)` (never `ReturnMode::None`), while preserving
/// caller UAF and invalid-release detection.
#[test]
fn ag3_return_member_address_and_indexed_member_address_certify() {
    if !clang_available() {
        return;
    }

    let expected_1 = ResourceFunctionContract::new(
        vec![ResourceParameterMode::Borrowed],
        ResourceReturnMode::Derived {
            parameter: 0,
            extent: DerivedExtent::Borrowed,
            nullable: true,
            const_dropped: false,
        },
    );
    let expected_2 = ResourceFunctionContract::new(
        vec![
            ResourceParameterMode::Borrowed,
            ResourceParameterMode::Borrowed,
        ],
        ResourceReturnMode::Derived {
            parameter: 0,
            extent: DerivedExtent::Borrowed,
            nullable: true,
            const_dropped: false,
        },
    );

    // 1. Direct `&p->f` on a null-guarded borrowed formal (`rd_kafka_conf` /
    // `rd_kafka_TopicDescription_topic_id` shape).
    let member_addr = "\
        struct conf { int level; }; \
        struct rk { struct conf rk_conf; }; \
        const struct conf *get_conf(const struct rk *rk) { \
            if (!rk) { return ((void *)0); } \
            return &rk->rk_conf; \
        } \
        void w(const struct rk *rk) { const struct conf *c = get_conf(rk); (void)c; }";
    let summaries = certified_summaries(member_addr);
    assert_eq!(summaries.get("get_conf"), Some(&expected_1));
    assert_ne!(
        summaries.get("get_conf").map(|c| c.result),
        Some(ResourceReturnMode::None)
    );

    // 2. Indexed member address `&p->a[i]` on a pointer member with a
    // `__SIZE_TYPE__` (LLP64-safe) index and bounds check
    // (`rd_kafka_UserScramCredentialsDescription_scramcredentialinfo` /
    // `mk_sched_next_target` shape).
    let indexed_ptr = "\
        struct worker { int id; }; \
        struct ctx { struct worker *workers; __SIZE_TYPE__ count; }; \
        struct worker *get_worker(struct ctx *ctx, __SIZE_TYPE__ idx) { \
            if (!ctx) { return ((void *)0); } \
            if (idx >= ctx->count) { return ((void *)0); } \
            return &ctx->workers[idx]; \
        } \
        void w(struct ctx *ctx, __SIZE_TYPE__ i) { struct worker *wk = get_worker(ctx, i); (void)wk; }";
    let idx_res = analyze(indexed_ptr);
    assert_eq!(
        function_outcome(&idx_res, "get_worker"),
        ("Safe".to_owned(), vec![]),
        "get_worker failed; w={:?}",
        function_outcome(&idx_res, "w"),
    );
    let idx_summaries = certified_summaries(indexed_ptr);
    assert_eq!(idx_summaries.get("get_worker"), Some(&expected_2));

    // 3. Indexed member address `&p->fixed[0]` on a fixed-size array member
    // with a decimal literal index and `int` variable index.
    let indexed_fixed = "\
        struct item { int v; }; \
        struct box { struct item items[4]; }; \
        struct item *first_item(struct box *b) { \
            if (!b) { return ((void *)0); } \
            return &b->items[0]; \
        } \
        struct item *nth_item(struct box *b, int idx) { \
            if (!b) { return ((void *)0); } \
            if (idx < 0 || idx >= 4) { return ((void *)0); } \
            return &b->items[idx]; \
        } \
        void w(struct box *b) { \
            struct item *a = first_item(b); \
            struct item *c = nth_item(b, 1); \
            (void)a; (void)c; \
        }";
    let fixed_summaries = certified_summaries(indexed_fixed);
    assert_eq!(fixed_summaries.get("first_item"), Some(&expected_1));
    assert_eq!(fixed_summaries.get("nth_item"), Some(&expected_2));

    // 4. Null-guarded ternary forms: `return p ? &p->f : NULL;` and
    // `return p ? &p->a[i] : NULL;`.
    let ternary_forms = "\
        struct item { int v; }; \
        struct box { struct item head; struct item *arr; }; \
        struct item *ternary_field(struct box *p) { \
            return p ? &p->head : ((void *)0); \
        } \
        struct item *ternary_indexed(struct box *p, __SIZE_TYPE__ idx) { \
            return p ? &p->arr[idx] : ((void *)0); \
        } \
        void w(struct box *p, __SIZE_TYPE__ i) { \
            struct item *a = ternary_field(p); \
            struct item *b = ternary_indexed(p, i); \
            (void)a; (void)b; \
        }";
    let ternary_summaries = certified_summaries(ternary_forms);
    assert_eq!(ternary_summaries.get("ternary_field"), Some(&expected_1));
    assert_eq!(ternary_summaries.get("ternary_indexed"), Some(&expected_2));
}

/// Card `AG3-RETURN-MEMBER-ADDRESS-DERIVED`: fail-closed negative and
/// soundness controls for `&p->f` and `&p->a[i]`.
#[test]
fn ag3_return_member_address_negative_and_soundness_controls() {
    if !clang_available() {
        return;
    }

    // 1. Caller UAF after freeing `p` and using the returned `&p->a[i]`.
    let caller_uaf = "\
        struct box { char data[16]; }; \
        char *get_slot(struct box *p, __SIZE_TYPE__ i) { \
            if (!p) { return ((void *)0); } \
            if (i >= 16) { return ((void *)0); } \
            return &p->data[i]; \
        } \
        void w(void) { \
            struct box *b = (struct box *) d_alloc(16); \
            if (!b) { return; } \
            char *s = get_slot(b, 0); \
            d_free(b); \
            d_len(s); \
        }";
    let uaf_res = analyze(caller_uaf);
    let (uaf_status, uaf_keys) = function_outcome(&uaf_res, "w");
    assert_ne!(uaf_status, "Safe", "UAF through &p->a[i] must not be Safe");
    assert!(
        uaf_keys
            .iter()
            .any(|d| d == "use_after_release" || d.contains("interior-borrow-ended")),
        "expected use_after_release or interior-borrow-ended, got {uaf_keys:?}"
    );

    // 2. Caller freeing the returned `&p->a[i]` must be refused.
    let caller_free = "\
        struct box { char data[16]; }; \
        char *get_slot(struct box *p, __SIZE_TYPE__ i) { \
            if (!p) { return ((void *)0); } \
            if (i >= 16) { return ((void *)0); } \
            return &p->data[i]; \
        } \
        void w(void) { \
            struct box *b = (struct box *) d_alloc(16); \
            if (!b) { return; } \
            char *s = get_slot(b, 0); \
            d_free(s); \
            d_free(b); \
        }";
    let free_res = analyze(caller_free);
    let (free_status, free_keys) = function_outcome(&free_res, "w");
    assert_ne!(free_status, "Safe", "freeing &p->a[i] must be refused");
    assert!(
        free_keys
            .iter()
            .any(|d| d == "invalid_release" || d.starts_with("unknown_alias:")),
        "expected invalid_release or unknown_alias, got {free_keys:?}"
    );

    // 3. Stack-local indexed address `&local.arr[i]` must be refused.
    let stack_indexed = "\
        struct box { int arr[4]; }; \
        int *stack_elem(int i) { \
            struct box local; \
            local.arr[0] = 1; \
            return &local.arr[i]; \
        } \
        void w(void) { int *q = stack_elem(0); (void)q; }";
    let stack_res = analyze(stack_indexed);
    assert_ne!(function_outcome(&stack_res, "stack_elem").0, "Safe");

    // 4. Tracked frame-owned allocation interior address `&p->arr[0]` must be
    // refused (never hide a leak).
    let tracked_indexed = "\
        struct box { int arr[4]; }; \
        int *leak_elem(void) { \
            struct box *p = (struct box *) d_alloc(16); \
            if (!p) { return ((void *)0); } \
            return &p->arr[0]; \
        } \
        void w(void) { int *q = leak_elem(); (void)q; }";
    let tracked_res = analyze(tracked_indexed);
    assert_ne!(function_outcome(&tracked_res, "leak_elem").0, "Safe");
    assert_ne!(function_outcome(&tracked_res, "w").0, "Safe");

    // 5. Side-effecting index (`i++` and call `next_idx()`) must be refused.
    let side_effect_inc = "\
        struct box { int arr[4]; }; \
        int *inc_elem(struct box *p, int i) { \
            if (!p) { return ((void *)0); } \
            return &p->arr[i++]; \
        } \
        void w(struct box *p) { int *q = inc_elem(p, 0); (void)q; }";
    let inc_res = analyze(side_effect_inc);
    assert_ne!(function_outcome(&inc_res, "inc_elem").0, "Safe");

    let side_effect_call = "\
        int next_idx(void); \
        struct box { int arr[4]; }; \
        int *call_elem(struct box *p) { \
            if (!p) { return ((void *)0); } \
            return &p->arr[next_idx()]; \
        } \
        void w(struct box *p) { int *q = call_elem(p); (void)q; }";
    let call_res = analyze(side_effect_call);
    assert_ne!(function_outcome(&call_res, "call_elem").0, "Safe");

    // 6. Unguarded nullable base `&p->arr[i]` must be refused.
    let unguarded_indexed = "\
        struct box { int arr[4]; }; \
        int *unguarded_elem(struct box *p, int i) { \
            return &p->arr[i]; \
        } \
        void w(struct box *p) { int *q = unguarded_elem(p, 0); (void)q; }";
    let unguarded_res = analyze(unguarded_indexed);
    assert_ne!(function_outcome(&unguarded_res, "unguarded_elem").0, "Safe");

    // 7. Union member indexed address must be refused.
    let union_indexed = "\
        union u { int arr[4]; long long x; }; \
        int *union_elem(union u *u, int i) { \
            if (!u) { return ((void *)0); } \
            return &u->arr[i]; \
        } \
        void w(union u *u) { int *q = union_elem(u, 0); (void)q; }";
    let union_res = analyze(union_indexed);
    assert_ne!(function_outcome(&union_res, "union_elem").0, "Safe");
}

/// Card **W43-DERIVED-SUMMARY-CONST-DROPPED-FROM-CHAIN**: end-to-end tests
/// verifying that inferred derived-result summaries recompute `const_dropped`
/// from the wrapper's own declared formal and return ABI types and enforce
/// caller write rules accordingly.
#[test]
fn w43_derived_summary_const_dropped_from_declared_types() {
    if !clang_available() {
        return;
    }

    // 1. Wrapper `char *wmut(char *s)` calling const-dropping `d_chr`:
    //    `const_dropped: false` and caller writing through the returned
    //    pointer is admitted (`Safe`).
    let mut_wrapper_write = "\
        char *wmut(char *s) { \
            if (!s) { return ((void *)0); } \
            return d_chr(s, 58); \
        } \
        void w(void) { \
            char *b = d_alloc(8); \
            char *p = wmut(b); \
            if (p) { *p = 'x'; } \
            d_free(b); \
        }";
    let summaries = certified_summaries(mut_wrapper_write);
    assert_eq!(
        summaries.get("wmut"),
        Some(&derived(1, 0, DerivedExtent::Interior, true, false))
    );
    let res = analyze(mut_wrapper_write);
    assert_eq!(function_outcome(&res, "wmut"), ("Safe".to_owned(), vec![]));
    assert_eq!(function_outcome(&res, "w"), ("Safe".to_owned(), vec![]));

    // 1b. Negative control: passing an already `const_dropped` pointer (from
    //     `d_chr`) into `wmut` preserves `const_dropped` across re-derivation,
    //     so writing through the result still refuses fail-closed.
    let mut_wrapper_over_const_dropped = "\
        char *wmut(char *s) { \
            if (!s) { return ((void *)0); } \
            return d_chr(s, 58); \
        } \
        void w(const char *s) { \
            char *p = d_chr(s, 58); \
            if (p) { \
                char *q = wmut(p); \
                if (q) { *q = 'x'; } \
            } \
        }";
    let res = analyze(mut_wrapper_over_const_dropped);
    assert_eq!(
        function_outcome(&res, "w"),
        ("Unknown".to_owned(), vec!["unknown_alias:q".to_owned()])
    );

    // 2. Wrapper `char *wconst(const char *s)` returning derived pointer:
    //    `const_dropped: true` and caller writing through the returned pointer
    //    is refused fail-closed (`Unknown`, `unknown_alias:p`).
    let const_wrapper_write = "\
        char *wconst(const char *s) { \
            if (!s) { return ((void *)0); } \
            return d_chr(s, 58); \
        } \
        void w(const char *s) { \
            char *p = wconst(s); \
            if (p) { *p = 'x'; } \
        }";
    let const_wrapper_read = "\
        char *wconst(const char *s) { \
            if (!s) { return ((void *)0); } \
            return d_chr(s, 58); \
        } \
        int w(const char *s) { \
            char *p = wconst(s); \
            int c = 0; \
            if (p) { c = *p; } \
            return c; \
        }";
    let summaries = certified_summaries(const_wrapper_read);
    assert_eq!(
        summaries.get("wconst"),
        Some(&derived(1, 0, DerivedExtent::Interior, true, true))
    );
    let write_res = analyze(const_wrapper_write);
    assert_eq!(
        function_outcome(&write_res, "w"),
        ("Unknown".to_owned(), vec!["unknown_alias:p".to_owned()])
    );
    let read_res = analyze(const_wrapper_read);
    assert_eq!(
        function_outcome(&read_res, "w"),
        ("Safe".to_owned(), vec![])
    );

    // 3. Wrapper `const char *wconst_ret(const char *s)` -> `const_dropped: false`.
    let const_ret_wrapper = "\
        const char *wconst_ret(const char *s) { \
            if (!s) { return ((void *)0); } \
            return d_chr(s, 58); \
        } \
        int w(const char *s) { \
            const char *p = wconst_ret(s); \
            int c = 0; \
            if (p) { c = *p; } \
            return c; \
        }";
    let summaries = certified_summaries(const_ret_wrapper);
    assert_eq!(
        summaries.get("wconst_ret"),
        Some(&derived(1, 0, DerivedExtent::Interior, true, false))
    );
    let res = analyze(const_ret_wrapper);
    assert_eq!(
        function_outcome(&res, "wconst_ret"),
        ("Safe".to_owned(), vec![])
    );
    assert_eq!(function_outcome(&res, "w"), ("Safe".to_owned(), vec![]));
}

/// Card W48-EXACT-RETURN-WITNESS-PRECISION: an ignored nonnullable derived call
/// (whose result is discarded, including `(void)`-casted forms) must NOT cut
/// the NULL witness search or destroy an allocation base's NULL witness on a
/// subsequent dereference, while used/bound derived results over unresolved
/// bases remain strictly fail-closed (never `infeasible`, never false `Safe`).
#[test]
fn w48_ignored_derived_call_preserves_allocation_null_witness() {
    if !clang_available() {
        return;
    }
    let mut environment = contracts();
    environment.insert_contract(
        "d_alloc_null",
        ResourceFunctionContract::new(
            vec![ResourceParameterMode::Borrowed],
            ResourceReturnMode::Owned { nullable: true },
        ),
    );
    // 1. Monkey-shaped pattern: nullable allocation followed by an ignored exact
    //    nonnullable derived call (`d_copy`, analogous to `memcpy`) then
    //    dereference of the allocation base without a NULL check.
    let ignored_exact = format!(
        "{DECLARATIONS} char *d_alloc_null(__SIZE_TYPE__ n); \
         void w(const char *src, __SIZE_TYPE__ len) {{ \
             char *location = d_alloc_null(len + 2); \
             d_copy(location, src, len); \
             location[len] = '/'; \
             d_free(location); \
         }}"
    );
    let report = qcore_c_gateway::null_deref::analyze_null_c11(
        &C11TranslationUnit {
            source: &ignored_exact,
            ..Default::default()
        },
        &["w".into()],
        &environment,
        &qcore_contract::bounds_contract::BoundsContracts::default(),
    )
    .unwrap();
    let caller = report.functions.iter().find(|r| r.function == "w").unwrap();
    assert_eq!(caller.verdict, "Unsafe", "{caller:?}");
    assert!(
        caller
            .triage
            .iter()
            .any(|r| r.status == "finding" && r.class == Some("null-on-allocation-failure")),
        "expected null-on-allocation-failure finding after ignored d_copy, got {caller:?}"
    );

    // 2. Explicit `(void)`-casted ignored derived call also preserves the
    //    allocation-failure NULL witness.
    let void_cast_ignored = format!(
        "{DECLARATIONS} char *d_alloc_null(__SIZE_TYPE__ n); \
         void w(const char *src, __SIZE_TYPE__ len) {{ \
             char *location = d_alloc_null(len + 2); \
             (void)d_copy(location, src, len); \
             *location = '/'; \
             d_free(location); \
         }}"
    );
    let void_report = qcore_c_gateway::null_deref::analyze_null_c11(
        &C11TranslationUnit {
            source: &void_cast_ignored,
            ..Default::default()
        },
        &["w".into()],
        &environment,
        &qcore_contract::bounds_contract::BoundsContracts::default(),
    )
    .unwrap();
    let void_caller = void_report
        .functions
        .iter()
        .find(|r| r.function == "w")
        .unwrap();
    assert_eq!(void_caller.verdict, "Unsafe", "{void_caller:?}");
    assert!(
        void_caller
            .triage
            .iter()
            .any(|r| r.status == "finding" && r.class == Some("null-on-allocation-failure")),
        "expected null-on-allocation-failure finding after (void)d_copy, got {void_caller:?}"
    );

    // 3. Ignored nullable interior derived call (`d_chr`, analogous to `strchr`)
    //    also preserves the allocation base's NULL witness.
    let ignored_lookup = format!(
        "{DECLARATIONS} char *d_alloc_null(__SIZE_TYPE__ n); \
         void w(void) {{ \
             char *p = d_alloc_null(8); \
             d_chr(p, 'a'); \
             *p = 0; \
             d_free(p); \
         }}"
    );
    let lookup_report = qcore_c_gateway::null_deref::analyze_null_c11(
        &C11TranslationUnit {
            source: &ignored_lookup,
            ..Default::default()
        },
        &["w".into()],
        &environment,
        &qcore_contract::bounds_contract::BoundsContracts::default(),
    )
    .unwrap();
    let lookup_caller = lookup_report
        .functions
        .iter()
        .find(|r| r.function == "w")
        .unwrap();
    assert_eq!(lookup_caller.verdict, "Unsafe", "{lookup_caller:?}");
    assert!(
        lookup_caller
            .triage
            .iter()
            .any(|r| r.status == "finding" && r.class == Some("null-on-allocation-failure")),
        "expected null-on-allocation-failure finding after ignored d_chr, got {lookup_caller:?}"
    );
}

/// Card W48-EXACT-RETURN-WITNESS-PRECISION negative controls: used/bound
/// derived results over unresolved bases must never become `infeasible` or
/// falsely `Safe`, whether dereferenced directly, offset, tested, or chained.
#[test]
fn w48_used_unresolved_derived_result_stays_fail_closed() {
    if !clang_available() {
        return;
    }
    let summaries = certified_summaries("char *identity(char *p) { return p; } void w(void) {}");
    let mut environment = contracts();
    environment.insert_contract("identity", summaries["identity"].clone());

    let cases = [
        (
            "chained_deref",
            "char *external(void); char *identity(char *p) { return p; } \
             int w(void) { char *p = external(); char *q = identity(p); char *r = identity(q); return *r; }",
        ),
        (
            "offset_deref",
            "char *external(void); char *identity(char *p) { return p; } \
             int w(void) { char *p = external(); char *q = identity(p); return *(q + 1); }",
        ),
        (
            "null_tested_deref",
            "char *external(void); char *identity(char *p) { return p; } \
             int w(void) { char *p = external(); char *q = identity(p); if (!q) { return *q; } return 0; }",
        ),
    ];

    for (label, source) in cases {
        let report = qcore_c_gateway::null_deref::analyze_null_c11(
            &C11TranslationUnit {
                source,
                ..Default::default()
            },
            &["identity".into(), "w".into()],
            &environment,
            &qcore_contract::bounds_contract::BoundsContracts::default(),
        )
        .unwrap();
        let caller = report.functions.iter().find(|r| r.function == "w").unwrap();
        assert_ne!(caller.verdict, "Safe", "{label}: {caller:?}");
        assert!(
            caller.triage.iter().all(|r| r.status != "infeasible"),
            "{label}: {caller:?}"
        );
    }
}
