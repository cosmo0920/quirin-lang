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

//! Card **CG26-ROUTE-T-VARIADICS** (K08 and K09's route-T half): Route T
//! (`typed_source.rs`) refuses variadic function signatures and `VAArgExpr`
//! fail-closed, while Route G (`analyze_unrestricted_c11`, gateway rule 11w)
//! certifies valid `va_start` / `va_arg` / `va_end` protocols and refuses
//! unbalanced ones.
//!
//! Negative fail-closed controls on Route T:
//! - variadic function definition `int subject(int a, ...)` -> refused
//!   (`function signature is outside the selected Unix profile`),
//! - variadic `void` function with `va_list` -> refused
//!   (`function signature is outside the selected Unix profile`),
//! - `va_arg` expression in return, initializer, assignment, and unreachable
//!   branch inside a non-variadic function -> refused
//!   (`unmodeled callback expression VAArgExpr`).
//!
//! Controls on Route G:
//! - balanced `va_start` / `va_arg` / `va_end` with owned resource custody ->
//!   `Safe` with certificate recheck,
//! - parameter `va_list` read via `va_arg` -> `Safe` with certificate recheck,
//! - unbalanced `va_start` without `va_end` -> non-`Safe`,
//! - early return skipping `va_end` -> non-`Safe`.
//!
//! Fixtures use `__SIZE_TYPE__` (no plain `long`, no `typedef enum`) and
//! freestanding `<stdarg.h>` so every contract position reads identically on
//! LP64 Linux and LLP64 Windows. Each `source` string defines one function.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    C11TranslationUnit, LegacyDiagnosticKind, ResourceContracts, UnrestrictedLegacyResult,
    check_legacy_safety_certificate,
};
use qcore_c_gateway::typed_source::{SourceImportProfile, SourceResult, import_source_functions};
use qcore_contract::contract_loader::load_resource_contract_sources;

const CONTRACTS: &str = "\
module contract;\n\
extern fn x_alloc(n: usize) -> ptr<mut, u8>\n\
contract { requires resource_contract_v1; ensures normal resource_borrowed(n);\n\
           ensures normal resource_return_owned(nonnull); };\n\
extern fn x_free(p: ptr<mut, u8>) -> unit\n\
contract { requires resource_contract_v1; ensures normal resource_released(p, nullable);\n\
           ensures normal resource_return_none(); };";

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows;
// `<stdarg.h>` is a Clang freestanding header.
const ROUTE_G_HEADER: &str = "\
#include <stdarg.h>\n\
void *x_alloc(__SIZE_TYPE__ n);\n\
void x_free(void *p);";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "route_t_variadics_boundary.qcore".to_owned(),
        CONTRACTS.to_owned(),
    )]))
    .expect("the synthetic contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent route-T variadics boundary test: {reason}");
            false
        }
    }
}

fn route_t_refusal(source: &str) -> String {
    let results = import_source_functions(
        &C11TranslationUnit {
            source,
            ..Default::default()
        },
        "cg26-route-t-variadics",
        &["subject"],
        &SourceImportProfile {
            records: &[],
            sizeof_types: &["int"],
            signature_constraints: &[],
            restricted_calls: &[],
        },
    )
    .unwrap_or_else(|error| panic!("Route T rejected unit before import: {error}\n{source}"));
    match results.into_iter().next() {
        Some(SourceResult::Unknown { reason, .. }) => reason,
        Some(SourceResult::Summary(summary)) => {
            panic!("expected Route T to refuse fail-closed, got Summary: {summary:?}\n{source}")
        }
        None => panic!("Route T returned no result for `subject`\n{source}"),
    }
}

fn analyze_route_g(body: &str) -> UnrestrictedLegacyResult {
    let source = format!("{ROUTE_G_HEADER}\n{body}\n");
    verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"))
}

// -- Route T negative fail-closed: variadic function signatures --------------

#[test]
fn route_t_refuses_variadic_function_definition() {
    if !clang_available() {
        return;
    }
    let reason = route_t_refusal("int subject(int a, ...) { return a; }");
    assert_eq!(
        reason, "function signature is outside the selected Unix profile",
        "unexpected Route T refusal: {reason}"
    );
}

#[test]
fn route_t_refuses_variadic_function_with_va_list_body() {
    if !clang_available() {
        return;
    }
    let reason = route_t_refusal(
        "#include <stdarg.h>\n\
         void subject(const char *fmt, ...) { va_list ap; va_start(ap, fmt); va_end(ap); }",
    );
    assert_eq!(
        reason, "function signature is outside the selected Unix profile",
        "unexpected Route T refusal: {reason}"
    );
}

// -- Route T negative fail-closed: VAArgExpr in non-variadic functions -------

#[test]
fn route_t_refuses_va_arg_in_return_expression() {
    if !clang_available() {
        return;
    }
    let reason = route_t_refusal(
        "#include <stdarg.h>\n\
         int subject(va_list ap) { return va_arg(ap, int); }",
    );
    assert_eq!(
        reason, "unmodeled callback expression VAArgExpr",
        "unexpected Route T refusal: {reason}"
    );
}

#[test]
fn route_t_refuses_va_arg_in_local_initializer() {
    if !clang_available() {
        return;
    }
    let reason = route_t_refusal(
        "#include <stdarg.h>\n\
         int subject(va_list ap) { int x = va_arg(ap, int); return x; }",
    );
    assert_eq!(
        reason, "unmodeled callback expression VAArgExpr",
        "unexpected Route T refusal: {reason}"
    );
}

#[test]
fn route_t_refuses_va_arg_in_assignment() {
    if !clang_available() {
        return;
    }
    let reason = route_t_refusal(
        "#include <stdarg.h>\n\
         int subject(va_list ap) { int x = 0; x = va_arg(ap, int); return x; }",
    );
    assert_eq!(
        reason, "unmodeled callback expression VAArgExpr",
        "unexpected Route T refusal: {reason}"
    );
}

#[test]
fn route_t_refuses_unreachable_va_arg_expression() {
    if !clang_available() {
        return;
    }
    let reason = route_t_refusal(
        "#include <stdarg.h>\n\
         int subject(va_list ap) { if (0) { return va_arg(ap, int); } return 0; }",
    );
    assert_eq!(
        reason, "unmodeled callback expression VAArgExpr",
        "unexpected Route T refusal: {reason}"
    );
}

// -- Route G positive controls: balanced va_list protocols -------------------

#[test]
fn route_g_certifies_balanced_va_start_va_arg_va_end() {
    if !clang_available() {
        return;
    }
    let result = analyze_route_g(
        "int subject(int n, ...) {\n\
             va_list ap;\n\
             void *p = x_alloc(16);\n\
             int x;\n\
             va_start(ap, n);\n\
             x = va_arg(ap, int);\n\
             va_end(ap);\n\
             x_free(p);\n\
             return x;\n\
         }",
    );
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe Route G result carries a certificate that rechecks");
        }
        other => panic!("expected Safe for balanced va_list protocol on Route G, got {other:?}"),
    }
}

#[test]
fn route_g_certifies_parameter_va_list_read() {
    if !clang_available() {
        return;
    }
    let result = analyze_route_g(
        "int subject(const char *fmt, va_list ap) {\n\
             int x;\n\
             x = va_arg(ap, int);\n\
             return x;\n\
         }",
    );
    match result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            check_legacy_safety_certificate(&certificate)
                .expect("a Safe Route G result carries a certificate that rechecks");
        }
        other => panic!("expected Safe for parameter va_list read on Route G, got {other:?}"),
    }
}

// -- Route G negative controls: unbalanced va_list protocols -----------------

#[test]
fn route_g_refuses_unbalanced_va_start_without_va_end() {
    if !clang_available() {
        return;
    }
    let result = analyze_route_g(
        "int subject(int n, ...) {\n\
             va_list ap;\n\
             int x;\n\
             va_start(ap, n);\n\
             x = va_arg(ap, int);\n\
             return x;\n\
         }",
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected non-Safe for unbalanced va_start without va_end, got {result:?}"
    );
    let summary = match &result {
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => &summary.functions["subject"],
        other => panic!("expected Unknown with partial summary, got {other:?}"),
    };
    assert!(
        summary.diagnostics.iter().any(|d| matches!(
            &d.kind,
            LegacyDiagnosticKind::Unsupported { description }
                if description.contains("va_list protocol refused:")
        )),
        "expected va_list protocol refusal diagnostic, got {:?}",
        summary.diagnostics
    );
}

#[test]
fn route_g_refuses_early_return_skipping_va_end() {
    if !clang_available() {
        return;
    }
    let result = analyze_route_g(
        "int subject(int n, ...) {\n\
             va_list ap;\n\
             int x = 0;\n\
             va_start(ap, n);\n\
             if (n) { return 0; }\n\
             x = va_arg(ap, int);\n\
             va_end(ap);\n\
             return x;\n\
         }",
    );
    assert!(
        !matches!(result, UnrestrictedLegacyResult::Safe(_)),
        "expected non-Safe for early return skipping va_end, got {result:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/route_t_variadics_boundary.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "route_t_variadics_boundary",
        "subject",
        "route_t_variadics_boundary",
        &verdict_lock::canonical_contracts_sha256(&[(
            "route_t_variadics_boundary.qcore",
            CONTRACTS,
        )]),
        &[
            (
                "route_t_refuses_variadic_function_definition",
                route_t_refuses_variadic_function_definition as fn(),
            ),
            (
                "route_t_refuses_variadic_function_with_va_list_body",
                route_t_refuses_variadic_function_with_va_list_body as fn(),
            ),
            (
                "route_t_refuses_va_arg_in_return_expression",
                route_t_refuses_va_arg_in_return_expression as fn(),
            ),
            (
                "route_t_refuses_va_arg_in_local_initializer",
                route_t_refuses_va_arg_in_local_initializer as fn(),
            ),
            (
                "route_t_refuses_va_arg_in_assignment",
                route_t_refuses_va_arg_in_assignment as fn(),
            ),
            (
                "route_t_refuses_unreachable_va_arg_expression",
                route_t_refuses_unreachable_va_arg_expression as fn(),
            ),
            (
                "route_g_certifies_balanced_va_start_va_arg_va_end",
                route_g_certifies_balanced_va_start_va_arg_va_end as fn(),
            ),
            (
                "route_g_certifies_parameter_va_list_read",
                route_g_certifies_parameter_va_list_read as fn(),
            ),
            (
                "route_g_refuses_unbalanced_va_start_without_va_end",
                route_g_refuses_unbalanced_va_start_without_va_end as fn(),
            ),
            (
                "route_g_refuses_early_return_skipping_va_end",
                route_g_refuses_early_return_skipping_va_end as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/route_t_variadics_boundary.verdicts.lock"
    ));
}
