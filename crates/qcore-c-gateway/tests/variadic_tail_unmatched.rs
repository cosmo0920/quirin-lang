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

//! Card CG26-TAIL-UNMATCHED-STATEMENTS: conformance controls for declared-tail
//! variadic statements that rule 11w's fallback cannot uniquely match to a
//! Clang AST `CallExpr` node or whose trailing actuals violate the tail
//! boundary.
//!
//! Fixture declarations use `__SIZE_TYPE__` (via `clang_gap::DECLARATIONS`)
//! with no plain `long` at contract positions and no `typedef enum`, so the
//! fixture reads identically under LP64 and LLP64.
//!
//! * **Negative fail-closed controls**: a variadic call whose tail contains an
//!   uncontracted call, passes a freed pointer, uses a macro-rewritten
//!   `_Generic` tail argument, uses an unmodeled pointer-arithmetic tail
//!   argument, sits inside an unmodeled comma expression, or shares a source
//!   line with an identical variadic call (ambiguous AST match) stays
//!   non-`Safe`.
//! * **Positive controls**: cleanly matched declared-tail variadic statements
//!   (`cg_fmt("%d", x);`, `cg_fmt("%s", "ok");`, and a live borrowed pointer
//!   `cg_fmt("%p", p);`) certify `Safe`.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyFunctionSummary, ResourceContracts,
    UnrestrictedLegacyResult, check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::{DECLARATIONS, clang_available};

const CG_FMT_CONTRACT: &str = "module contract;\n\
extern fn cg_fmt(format: ptr<const, u8>) -> unit\n\
contract {\n\
    requires resource_contract_v1;\n\
    ensures normal resource_borrowed(format);\n\
    ensures normal resource_return_none();\n\
    ensures normal resource_variadic_borrowed_tail();\n\
};\n";

const PROTOTYPES: &str = "\
void cg_fmt(const char *format, ...);
int uncontracted_int(void);
#define CG_GENERIC_INT(v) _Generic((v), int: (v), default: 0)
";

fn contracts() -> ResourceContracts {
    let mut sources: BTreeMap<String, String> = clang_gap::contract_sources();
    sources.insert("cg_fmt.qcore".to_owned(), CG_FMT_CONTRACT.to_owned());
    load_resource_contract_sources(&sources)
        .unwrap_or_else(|error| panic!("fixture contracts rejected: {error}"))
}

fn run(body: &str) -> LegacyFunctionSummary {
    let source = format!("{DECLARATIONS}\n{PROTOTYPES}\n{body}\n");
    let outcome = verdict_lock::analyze_recorded_c11(
        &C11TranslationUnit {
            source: &source,
            ..Default::default()
        },
        "subject",
        &contracts(),
        "",
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{source}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    match &outcome {
        UnrestrictedLegacyResult::Safe(certificate) => {
            certificate.summary.functions["subject"].clone()
        }
        UnrestrictedLegacyResult::Unsafe(summary) => summary.functions["subject"].clone(),
        UnrestrictedLegacyResult::Unknown {
            partial: Some(summary),
            ..
        } => summary.functions["subject"].clone(),
        other => panic!("no summary for `subject`: {other:?}"),
    }
}

#[test]
fn tail_with_uncontracted_call_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let summary = run("void subject(const char *fmt) { cg_fmt(fmt, uncontracted_int()); }");
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "uncontracted call in variadic tail must not certify Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn tail_with_freed_pointer_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let summary = run("void subject(void) { void *p = q_alloc(); q_free(p); cg_fmt(\"%p\", p); }");
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "freed pointer in variadic tail must not certify Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn tail_with_generic_macro_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let summary = run("void subject(const char *fmt, void *p, int x) { \
             cg_fmt(fmt, _Generic((x), int: *(int *)p, default: *(int *)p)); \
         }");
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "_Generic-rewritten tail argument must not certify Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn tail_with_pointer_arithmetic_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let summary = run("void subject(const char *fmt) { void *p = q_alloc(); \
         cg_fmt(fmt, *(int *)((char *)p + 4)); q_free(p); }");
    assert_ne!(
        summary.status,
        AnalysisStatus::Safe,
        "unmodeled pointer-arithmetic tail argument must not certify Safe: {:?}",
        summary.diagnostics
    );
}

#[test]
fn tail_in_comma_expression_and_ambiguous_same_line_calls_stay_non_safe() {
    if !clang_available() {
        return;
    }
    let comma =
        run("void subject(void) { void *p = q_alloc(); (void)0, cg_fmt(\"%p\", p); q_free(p); }");
    assert_ne!(
        comma.status,
        AnalysisStatus::Safe,
        "variadic call inside comma expression must not certify Safe: {:?}",
        comma.diagnostics
    );
    let ambiguous = run("void subject(void) { void *p = q_alloc(); \
         cg_fmt(\"%p\", p); cg_fmt(\"%p\", p); q_free(p); }");
    assert_ne!(
        ambiguous.status,
        AnalysisStatus::Safe,
        "two identical variadic calls on one line must not certify Safe: {:?}",
        ambiguous.diagnostics
    );
}

#[test]
fn cleanly_matched_declared_tail_statements_certify_safe() {
    if !clang_available() {
        return;
    }
    for body in [
        "void subject(int x) { cg_fmt(\"%d\", x); }",
        "void subject(void) { cg_fmt(\"%s\", \"ok\"); }",
        "void subject(void) {\nvoid *p = q_alloc();\ncg_fmt(\"%p\", p);\nq_free(p);\n}",
    ] {
        let summary = run(body);
        assert_eq!(
            summary.status,
            AnalysisStatus::Safe,
            "{body}: {:?}",
            summary.diagnostics
        );
    }
}

/// Every case above, replayed and pinned by
/// `locks/variadic_tail_unmatched.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "variadic_tail_unmatched",
        "subject",
        "variadic_tail_unmatched",
        &verdict_lock::canonical_contracts_sha256(&[("cg_fmt.qcore", CG_FMT_CONTRACT)]),
        &[
            (
                "tail_with_uncontracted_call_stays_non_safe",
                tail_with_uncontracted_call_stays_non_safe as fn(),
            ),
            (
                "tail_with_freed_pointer_stays_non_safe",
                tail_with_freed_pointer_stays_non_safe as fn(),
            ),
            (
                "tail_with_generic_macro_stays_non_safe",
                tail_with_generic_macro_stays_non_safe as fn(),
            ),
            (
                "tail_with_pointer_arithmetic_stays_non_safe",
                tail_with_pointer_arithmetic_stays_non_safe as fn(),
            ),
            (
                "tail_in_comma_expression_and_ambiguous_same_line_calls_stay_non_safe",
                tail_in_comma_expression_and_ambiguous_same_line_calls_stay_non_safe as fn(),
            ),
            (
                "cleanly_matched_declared_tail_statements_certify_safe",
                cleanly_matched_declared_tail_statements_certify_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/variadic_tail_unmatched.verdicts.lock"));
}
