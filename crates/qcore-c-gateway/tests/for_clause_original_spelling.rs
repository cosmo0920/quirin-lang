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

//! Card **W45-FOR-CLAUSE-ORIGINAL-SPELLING** — `for` header `init` and
//! `increment` clauses are classified directly from their original token
//! spelling (preserving `(`, `)`, `[`, `]`) through the ordinary statement
//! classifier, rather than stripping grouping tokens into flat identifier
//! lists.
//!
//! Every fixture uses LLP64-safe types (`__SIZE_TYPE__`, no plain `long` or
//! `unsigned long` at contract positions) so the same preprocessed text reads
//! identically on Linux (LP64) and Windows (LLP64).

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, LegacyDiagnosticKind, LegacyFunctionSummary, LegacyProgramSummary,
    ResourceContracts, analyze_legacy_c_translation_unit,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

// LLP64-safe synthetic declarations: `__SIZE_TYPE__` avoids plain `long`.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ q_size_t; \
void *q_alloc(void); \
void q_free(void *); \
void unmodeled(void *); \
q_size_t unmodeled_step(q_size_t); \
typedef void (*rel_t)(void *); \
rel_t q_pick(void); \
struct node { struct node *next; }; \
int c;";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "q_base.qcore".to_owned(),
        include_str!("fixtures/contracts/q_base.qv").to_owned(),
    )]))
    .expect("the fixture contracts load")
}

fn body(source: &str) -> LegacyProgramSummary {
    analyze_legacy_c_translation_unit(
        &format!("{DECLARATIONS}\nvoid subject(void) {{ {source} }}\n"),
        "subject",
        &contracts(),
    )
    .expect("the fixture tokenizes")
}

fn unit(source: &str) -> LegacyProgramSummary {
    analyze_legacy_c_translation_unit(
        &format!("{DECLARATIONS}\n{source}\n"),
        "subject",
        &contracts(),
    )
    .expect("the fixture tokenizes")
}

fn subject(summary: &LegacyProgramSummary) -> &LegacyFunctionSummary {
    summary
        .functions
        .get("subject")
        .expect("subject summary present")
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

fn has_double_release(summary: &LegacyFunctionSummary) -> bool {
    summary
        .diagnostics
        .iter()
        .any(|diagnostic| matches!(diagnostic.kind, LegacyDiagnosticKind::DoubleRelease { .. }))
}

// ---------------------------------------------------------------------------
// Positive admissions from original token spelling.
// ---------------------------------------------------------------------------

#[test]
fn tailq_foreach_safe_parenthesised_assignment_in_for_clauses_is_safe() {
    let run = body(
        "int elm; int tmpelm = 1; \
         for ((elm) = 0; elm < 3; (elm) = (tmpelm)) { }",
    );
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Safe, "{result:#?}");
    assert!(unsupported(result).is_empty(), "{result:#?}");
}

#[test]
fn parenthesised_scalar_steps_in_for_increment_are_safe() {
    for increment in ["(i)++", "++(i)", "(i++)", "(++i)"] {
        let run = body(&format!("int i; for ((i) = 0; i < 4; {increment}) {{ }}"));
        let result = subject(&run);
        assert_eq!(
            result.status,
            AnalysisStatus::Safe,
            "increment `{increment}`: {result:#?}"
        );
        assert!(
            unsupported(result).is_empty(),
            "increment `{increment}`: {result:#?}"
        );
    }
}

#[test]
fn admitted_contracted_release_in_for_init_models_the_release() {
    let run = body("void *p = q_alloc(); if (p == 0) return; for (q_free(p); c; ) { }");
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Safe, "{result:#?}");
    assert!(unsupported(result).is_empty(), "{result:#?}");
}

#[test]
fn admitted_contracted_parenthesised_callee_in_for_init_models_the_release() {
    let run = body("void *p = q_alloc(); if (p == 0) return; for ((q_free)(p); c; ) { }");
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Safe, "{result:#?}");
    assert!(unsupported(result).is_empty(), "{result:#?}");
}

#[test]
fn admitted_contracted_acquisition_in_for_init_models_the_acquisition() {
    // Acquisition in `init` followed by release after the loop certifies Safe.
    let run = body("void *p; for (p = q_alloc(); c; ) { } q_free(p);");
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Safe, "{result:#?}");
    assert!(unsupported(result).is_empty(), "{result:#?}");

    // Without the release, the acquisition in `init` is accused as a Leak
    // (never degraded to NoOp).
    let leaked = body("void *p; for (p = q_alloc(); c; ) { }");
    let leaked_result = subject(&leaked);
    assert_eq!(
        leaked_result.status,
        AnalysisStatus::Unsafe,
        "{leaked_result:#?}"
    );
    assert!(
        leaked_result
            .diagnostics
            .iter()
            .any(|diagnostic| matches!(diagnostic.kind, LegacyDiagnosticKind::Leak { .. })),
        "{leaked_result:#?}"
    );
}

#[test]
fn tailq_foreach_parenthesised_member_chain_list_traversal_is_admitted() {
    let run = unit(
        "void subject(struct node *head) { \
             struct node *e; \
             for ((e) = (head); e != 0; (e) = ((e)->next)) { } \
         }",
    );
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Safe, "{result:#?}");
    assert!(unsupported(result).is_empty(), "{result:#?}");
}

// ---------------------------------------------------------------------------
// Fail-closed negative controls: calls and accesses NEVER degrade to NoOp.
// ---------------------------------------------------------------------------

#[test]
fn double_release_via_q_free_in_for_init_is_accused() {
    let run = body("void *p = q_alloc(); if (p == 0) return; q_free(p); for (q_free(p); c; ) { }");
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Unsafe, "{result:#?}");
    assert!(has_double_release(result), "{result:#?}");
}

#[test]
fn double_release_via_q_free_in_for_increment_is_accused() {
    let run = body(
        "void *p = q_alloc(); if (p == 0) return; \
         q_size_t i; for (i = 0; i < 2; q_free(p)) { i++; }",
    );
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Unsafe, "{result:#?}");
    assert!(has_double_release(result), "{result:#?}");
}

#[test]
fn uncontracted_call_in_for_init_stays_unknown_never_noop() {
    let run =
        body("void *p = q_alloc(); if (p == 0) return; for (unmodeled(p); c; ) { } q_free(p);");
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Unknown, "{result:#?}");
    assert!(
        unsupported(result)
            .iter()
            .any(|description| description == "call to uncontracted function `unmodeled`"),
        "unsupported: {:?}",
        unsupported(result)
    );
}

#[test]
fn uncontracted_call_in_for_increment_stays_unknown_never_noop() {
    let run = body(
        "void *p = q_alloc(); if (p == 0) return; \
         q_size_t i; for (i = 0; i < 3; unmodeled(p)) { i++; } q_free(p);",
    );
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Unknown, "{result:#?}");
    assert!(
        unsupported(result)
            .iter()
            .any(|description| description == "call to uncontracted function `unmodeled`"),
        "unsupported: {:?}",
        unsupported(result)
    );
}

#[test]
fn uncontracted_call_assignment_in_for_clauses_reports_call_refusal() {
    let run = unit(
        "void subject(q_size_t n) { \
             for (n = unmodeled_step(0); n < 3; n = unmodeled_step(n)) { } \
         }",
    );
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Unknown, "{result:#?}");
    assert!(
        unsupported(result)
            .iter()
            .any(|description| description == "call to uncontracted function `unmodeled_step`"),
        "unsupported: {:?}",
        unsupported(result)
    );
}

#[test]
fn subscripted_for_init_and_increment_classify_accurately_and_never_noop() {
    // Subscripted store of a tracked pointer into an array slot is unmodeled
    // and stays strictly fail-closed Unknown (never degrades to NoOp).
    let init_run = unit(
        "void subject(void **a, q_size_t i) { \
             void *p = q_alloc(); \
             for (a[i] = p; i < 3; i++) { } \
             q_free(p); \
         }",
    );
    assert_eq!(
        subject(&init_run).status,
        AnalysisStatus::Unknown,
        "{:#?}",
        subject(&init_run)
    );

    let inc_run = unit(
        "void subject(void **a, q_size_t i) { \
             void *p = q_alloc(); \
             for (i = 0; i < 3; a[i] = p) { i++; } \
             q_free(p); \
         }",
    );
    assert_eq!(
        subject(&inc_run).status,
        AnalysisStatus::Unknown,
        "{:#?}",
        subject(&inc_run)
    );
}

#[test]
fn unmodeled_parenthesised_member_store_in_for_increment_stays_unknown() {
    let run = unit(
        "void subject(struct node *head) { \
             struct node *e = head; \
             void *p = q_alloc(); \
             q_size_t i; \
             for (i = 0; i < 2; ((e)->next) = (struct node *)p) { i++; } \
             q_free(p); \
         }",
    );
    let result = subject(&run);
    assert_eq!(result.status, AnalysisStatus::Unknown, "{result:#?}");
    assert!(!unsupported(result).is_empty(), "{result:#?}");
}

#[test]
fn opaque_callee_in_for_clauses_stays_unknown_never_noop() {
    let init_run =
        body("void *p = q_alloc(); if (p == 0) return; for (q_pick()(p); c; ) { } q_free(p);");
    assert_eq!(
        subject(&init_run).status,
        AnalysisStatus::Unknown,
        "{:#?}",
        subject(&init_run)
    );

    let inc_run = body(
        "void *p = q_alloc(); if (p == 0) return; \
         q_size_t i; for (i = 0; i < 2; q_pick()(p)) { i++; } q_free(p);",
    );
    assert_eq!(
        subject(&inc_run).status,
        AnalysisStatus::Unknown,
        "{:#?}",
        subject(&inc_run)
    );
}
