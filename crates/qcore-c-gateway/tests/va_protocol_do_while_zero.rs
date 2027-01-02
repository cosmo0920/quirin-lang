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

//! Card **CG26-VA-PROTOCOL-PRECISION**: `do { ... } while (0)` macro wrappers
//! in `va_list_protocol::check`.
//!
//! Omitting the unreachable back-edge strictly for literal-zero `do { ... }
//! while (0)` allows single-execution macro bodies (`va_arg`, `va_start`/
//! `va_end`, or whole-list forwarding) to certify `Safe` with certificate
//! recheck, while keeping non-zero/non-literal `do { ... } while (cond)`
//! loops, genuine second passes, missing `va_end`, use-after-`va_end`, inner-
//! block `va_list` declarations, and conditional `va_list` events strictly
//! fail-closed.
//!
//! LLP64-safe: uses `__SIZE_TYPE__` via `support/clang_gap.rs`, no plain
//! `long`, no `typedef enum`, and one function per `source` string.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyFunctionSummary,
    ResourceContracts, UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::G;
use clang_gap::clang_available;

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> clang_gap::G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

const HELPER_CONTRACT: &str = "module contract;\n\
extern fn helper_v(format: ptr<const, u8>, list: va_list) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(format);\n\
    ensures normal resource_borrowed(list);\n\
    ensures normal resource_return_none();\n\
};\n";

const STDARG: &str = "#include <stdarg.h>\nvoid helper_v(const char *format, va_list list);\n";

fn protocol(reason: &str) -> String {
    format!("va_list protocol refused: {reason}")
}

fn va(source: &str) -> G {
    g(&format!("{STDARG}{source}"))
}

fn with_helper() -> ResourceContracts {
    let mut sources = BTreeMap::new();
    sources.insert("helper_v.qcore".to_owned(), HELPER_CONTRACT.to_owned());
    for (name, text) in clang_gap::contract_sources() {
        sources.insert(name, text);
    }
    load_resource_contract_sources(&sources).expect("fixture contracts load")
}

fn run_with_helper(source: &str) -> LegacyFunctionSummary {
    let text = format!("{}\n{STDARG}{source}\n", clang_gap::DECLARATIONS);
    let result = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &with_helper(),
        "contracts: with helper",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &result {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    match &result {
        UnrestrictedLegacyResult::Safe(certificate) => {
            certificate.summary.functions["subject"].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary) => summary.functions["subject"].clone(),
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions["subject"].clone(),
        other => panic!("no summary: {other:?}"),
    }
}

fn unsupported(summary: &LegacyFunctionSummary) -> Vec<String> {
    summary
        .diagnostics
        .iter()
        .filter_map(|diagnostic| match &diagnostic.kind {
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            _ => None,
        })
        .collect()
}

// ---------------------------------------------------------------------------
// Positive: single-execution `do { ... } while (0)` macro wrappers -> Safe
// ---------------------------------------------------------------------------

#[test]
fn do_while_zero_va_arg_is_safe() {
    if !clang_available() {
        return;
    }
    let run = va(
        "int subject(int n, ...) { va_list ap; int x = 0; va_start(ap, n); \
         do { x = va_arg(ap, int); } while (0); va_end(ap); return x; }",
    );
    assert!(run.safe(), "{run:?}");
}

#[test]
fn do_while_zero_start_and_end_is_safe() {
    if !clang_available() {
        return;
    }
    let run = va("int subject(int n, ...) { va_list ap; int x = 0; \
         do { va_start(ap, n); x = va_arg(ap, int); va_end(ap); } while (0); return x; }");
    assert!(run.safe(), "{run:?}");
}

#[test]
fn do_while_zero_helper_forwarding_is_safe() {
    if !clang_available() {
        return;
    }
    let summary = run_with_helper(
        "void subject(const char *fmt, ...) { va_list ap; va_start(ap, fmt); \
         do { helper_v(fmt, ap); } while (0); va_end(ap); }",
    );
    assert_eq!(
        summary.status,
        AnalysisStatus::Safe,
        "{:?}",
        summary.diagnostics
    );
}

#[test]
fn do_while_parenthesised_and_suffixed_zero_is_safe() {
    if !clang_available() {
        return;
    }
    for cond in ["(0)", "0u", "0L", "0UL", "0LL", "0ULL"] {
        let source = format!(
            "void subject(const char *fmt, ...) {{ va_list ap; va_start(ap, fmt); \
             do {{ helper_v(fmt, ap); }} while ({cond}); va_end(ap); }}"
        );
        let summary = run_with_helper(&source);
        assert_eq!(
            summary.status,
            AnalysisStatus::Safe,
            "cond `{cond}`: {:?}",
            summary.diagnostics
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed: real loops and genuine protocol violations -> refused
// ---------------------------------------------------------------------------

#[test]
fn do_while_non_literal_condition_retains_back_edge_for_start() {
    if !clang_available() {
        return;
    }
    let run = va("int subject(int cond, ...) { va_list ap; int x = 0; \
         do { va_start(ap, cond); x = va_arg(ap, int); } while (cond); \
         va_end(ap); return x; }");
    assert!(run.unknown(), "{run:?}");
    assert!(
        run.refused(&protocol(
            "`va_start`/`va_copy` into `ap`, which may already be started"
        )),
        "{run:?}"
    );
}

#[test]
fn do_while_non_literal_condition_retains_back_edge_for_forwarding() {
    if !clang_available() {
        return;
    }
    let summary = run_with_helper(
        "void subject(int cond, const char *fmt, ...) { va_list ap; va_start(ap, fmt); \
         do { helper_v(fmt, ap); } while (cond); va_end(ap); }",
    );
    assert_eq!(summary.status, AnalysisStatus::Unknown, "{summary:?}");
    assert!(
        unsupported(&summary).iter().any(|d| {
            d == &protocol(
                "`ap` may be read after `va_end`, after being passed to a callee, or before `va_start`",
            )
        }),
        "{:?}",
        summary.diagnostics
    );
}

#[test]
fn do_while_nonzero_literal_retains_back_edge() {
    if !clang_available() {
        return;
    }
    let summary = run_with_helper(
        "void subject(const char *fmt, ...) { va_list ap; va_start(ap, fmt); \
         do { helper_v(fmt, ap); } while (1); va_end(ap); }",
    );
    assert_eq!(summary.status, AnalysisStatus::Unknown, "{summary:?}");
}

#[test]
fn missing_va_end_inside_do_while_zero_is_refused() {
    if !clang_available() {
        return;
    }
    let run = va("int subject(int n, ...) { va_list ap; int x = 0; \
         do { va_start(ap, n); x = va_arg(ap, int); } while (0); return x; }");
    assert!(run.unknown(), "{run:?}");
    assert!(
        run.refused(&protocol("`ap` may reach a function exit without `va_end`")),
        "{run:?}"
    );
}

#[test]
fn double_va_start_inside_do_while_zero_is_refused() {
    if !clang_available() {
        return;
    }
    let run = va("void subject(int n, ...) { va_list ap; \
         do { va_start(ap, n); va_start(ap, n); va_end(ap); } while (0); }");
    assert!(run.unknown(), "{run:?}");
    assert!(
        run.refused(&protocol(
            "`va_start`/`va_copy` into `ap`, which may already be started"
        )),
        "{run:?}"
    );
}

#[test]
fn va_arg_after_va_end_inside_do_while_zero_is_refused() {
    if !clang_available() {
        return;
    }
    let run = va("int subject(int n, ...) { va_list ap; int x = 0; \
         do { va_start(ap, n); va_end(ap); x = va_arg(ap, int); } while (0); return x; }");
    assert!(run.unknown(), "{run:?}");
    assert!(
        run.refused(&protocol(
            "`ap` may be read after `va_end`, after being passed to a callee, or before `va_start`"
        )),
        "{run:?}"
    );
}

#[test]
fn inner_block_va_list_and_conditional_event_stay_refused() {
    if !clang_available() {
        return;
    }
    let inner_decl = va("int subject(int n, ...) { int x = 0; \
         do { va_list ap; va_start(ap, n); x = va_arg(ap, int); va_end(ap); } while (0); \
         return x; }");
    assert!(inner_decl.unknown(), "{inner_decl:?}");
    assert!(
        inner_decl.refused(&protocol(
            "`ap` is not a plain local of the function's outermost block"
        )),
        "{inner_decl:?}"
    );

    let conditional = va(
        "int subject(int n, ...) { va_list ap; int x = 0; va_start(ap, n); \
         do { x = n ? va_arg(ap, int) : 0; } while (0); va_end(ap); return x; }",
    );
    assert!(conditional.unknown(), "{conditional:?}");
    assert!(
        conditional.refused(&protocol(
            "a `va_list` operation under a conditional operator or an unevaluated operand"
        )),
        "{conditional:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/va_protocol_do_while_zero.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "va_protocol_do_while_zero",
        "subject",
        "va_protocol_do_while_zero",
        &verdict_lock::canonical_contracts_sha256(&[("helper_v.qcore", HELPER_CONTRACT)]),
        &[
            (
                "do_while_zero_va_arg_is_safe",
                do_while_zero_va_arg_is_safe as fn(),
            ),
            (
                "do_while_zero_start_and_end_is_safe",
                do_while_zero_start_and_end_is_safe as fn(),
            ),
            (
                "do_while_zero_helper_forwarding_is_safe",
                do_while_zero_helper_forwarding_is_safe as fn(),
            ),
            (
                "do_while_parenthesised_and_suffixed_zero_is_safe",
                do_while_parenthesised_and_suffixed_zero_is_safe as fn(),
            ),
            (
                "do_while_non_literal_condition_retains_back_edge_for_start",
                do_while_non_literal_condition_retains_back_edge_for_start as fn(),
            ),
            (
                "do_while_non_literal_condition_retains_back_edge_for_forwarding",
                do_while_non_literal_condition_retains_back_edge_for_forwarding as fn(),
            ),
            (
                "do_while_nonzero_literal_retains_back_edge",
                do_while_nonzero_literal_retains_back_edge as fn(),
            ),
            (
                "missing_va_end_inside_do_while_zero_is_refused",
                missing_va_end_inside_do_while_zero_is_refused as fn(),
            ),
            (
                "double_va_start_inside_do_while_zero_is_refused",
                double_va_start_inside_do_while_zero_is_refused as fn(),
            ),
            (
                "va_arg_after_va_end_inside_do_while_zero_is_refused",
                va_arg_after_va_end_inside_do_while_zero_is_refused as fn(),
            ),
            (
                "inner_block_va_list_and_conditional_event_stay_refused",
                inner_block_va_list_and_conditional_event_stay_refused as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/va_protocol_do_while_zero.verdicts.lock"
    ));
}
