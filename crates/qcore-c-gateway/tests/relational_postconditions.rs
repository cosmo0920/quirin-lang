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

//! Card CG23-RELATIONAL-POSTCONDITIONS (gateway rule 11r): return-code ×
//! resource postconditions at call sites, exit-specific summaries, and the
//! body check of a declared disposition, on route G.
//!
//! The `rp_*` contracts (`fixtures/contracts/relational_post.qv`) and the
//! `q_*` family (`q_base.qv`) are synthetic trusted test assumptions. A
//! `Safe` here is `Safe` over them and promotes nothing.

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::{
    AnalysisStatus, C11TranslationUnit, LegacyDiagnosticKind, LegacyProgramSummary,
    ResourceContracts, UnrestrictedLegacyResult, analyze_unrestricted_c11,
    check_legacy_safety_certificate,
};
use qcore_contract::contract_loader::load_resource_contract_sources;

const DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *p); void q_transfer(void *p);
int rp_take(void *p);
int rp_open_list(const char *name, void **out);
void rp_free_list(void *list);
int rp_release_on_error(void *p);
int rp_contradicted(void *p);
";

const UNTESTED: &str = "relational-untested";
const WITHDRAWN: &str = "relational-withdrawn";

fn contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "q_base.qcore".to_owned(),
            include_str!("fixtures/contracts/q_base.qv").to_owned(),
        ),
        (
            "relational_post.qcore".to_owned(),
            include_str!("fixtures/contracts/relational_post.qv").to_owned(),
        ),
    ]))
    .expect("the CG23 fixture contracts load")
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent CG23 test: {reason}");
            false
        }
    }
}

#[derive(Debug)]
struct Outcome {
    status: AnalysisStatus,
    diagnostics: Vec<String>,
    unsupported: Vec<String>,
    /// Each leaf with its analysed line.
    located: Vec<(String, usize)>,
}

impl Outcome {
    fn safe(&self) -> bool {
        self.status == AnalysisStatus::Safe
    }
    fn refused_with(&self, key: &str) -> bool {
        self.unsupported.iter().any(|d| d.contains(key))
    }
    fn has(&self, fragment: &str) -> bool {
        self.diagnostics.iter().any(|d| d.contains(fragment))
    }
}

fn summary_of(outcome: &UnrestrictedLegacyResult) -> Option<&LegacyProgramSummary> {
    match outcome {
        UnrestrictedLegacyResult::Safe(certificate) => Some(&certificate.summary),
        UnrestrictedLegacyResult::Unsafe(summary) => Some(summary),
        UnrestrictedLegacyResult::Unknown { partial, .. } => partial.as_ref(),
    }
}

fn run(source: &str) -> Outcome {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = summary_of(&outcome)
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("no row for `subject`: {outcome:?}"));
    Outcome {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
        located: result
            .diagnostics
            .iter()
            .map(|d| (format!("{:?}", d.kind), d.line))
            .collect(),
        unsupported: result
            .diagnostics
            .iter()
            .filter_map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                _ => None,
            })
            .collect(),
    }
}

// ---------------------------------------------------------------------------
// Declared dispositions at the call site
// ---------------------------------------------------------------------------

#[test]
fn a_tested_transfer_instantiates_each_edge() {
    if !clang_available() {
        return;
    }
    // The brief's shape: transferred on 0, released by the caller otherwise.
    for source in [
        "void subject(void) { void *p = q_alloc(); if (rp_take(p) == 0) { } else q_free(p); }",
        "void subject(void) { void *p = q_alloc(); if (rp_take(p) != 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); if (rp_take(p)) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); if (!rp_take(p)) return; q_free(p); }",
        "void subject(void) { void *p = q_alloc(); if (0 != rp_take(p)) q_free(p); }",
    ] {
        let outcome = run(source);
        assert!(outcome.safe(), "{source}: {outcome:?}");
    }
}

#[test]
fn the_same_call_without_a_test_is_not_safe() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *p = q_alloc(); rp_take(p); }",
        // Card RELATIONAL-INIT-DECLARATOR: the initialized declaration is now
        // read when tested next (rule 11r(10)); untested, it still refuses.
        "void subject(void) { void *p = q_alloc(); int rc = rp_take(p); (void)rc; q_free(p); }",
        "void subject(void) { void *p = q_alloc(); int rc; rc = rp_take(p); (void)rc; }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "{source}: {outcome:?}");
        assert!(outcome.refused_with(UNTESTED), "{source}: {outcome:?}");
    }
}

#[test]
fn a_test_that_does_not_separate_the_classes_is_refused() {
    if !clang_available() {
        return;
    }
    // `>= 0` reaches both the `eq 0` and the `ne 0` class.
    let outcome =
        run("void subject(void) { void *p = q_alloc(); if (rp_take(p) >= 0) q_free(p); }");
    assert!(!outcome.safe(), "{outcome:?}");
    // A connective is no accepted test.
    let outcome = run(
        "void subject(int c) { void *p = q_alloc(); if (c && rp_take(p) == 0) return; q_free(p); }",
    );
    assert!(!outcome.safe(), "{outcome:?}");
}

#[test]
fn each_edge_carries_its_own_class() {
    if !clang_available() {
        return;
    }
    // Freed on the edge where it was transferred: a violation candidate.
    let outcome =
        run("void subject(void) { void *p = q_alloc(); if (rp_take(p) == 0) q_free(p); }");
    assert!(!outcome.safe(), "{outcome:?}");
    assert_eq!(outcome.status, AnalysisStatus::Unsafe, "{outcome:?}");
    // Kept on the failure edge and never released: a leak candidate.
    let outcome = run("void subject(void) { void *p = q_alloc(); if (rp_take(p) != 0) return; }");
    assert_eq!(outcome.status, AnalysisStatus::Unsafe, "{outcome:?}");
    assert!(outcome.has("Leak"), "{outcome:?}");
}

#[test]
fn a_stored_return_tested_next_is_the_tested_call() {
    if !clang_available() {
        return;
    }
    let outcome = run(
        "void subject(void) { void *p = q_alloc(); int rc; rc = rp_take(p); if (rc != 0) q_free(p); }",
    );
    assert!(outcome.safe(), "{outcome:?}");
    let outcome = run(
        "void subject(void) { void *p = q_alloc(); int rc; rc = rp_release_on_error(p); if (rc < 0) return; q_free(p); }",
    );
    assert!(outcome.safe(), "{outcome:?}");
}

/// Card RELATIONAL-REWRITE-LINE-ORDER: the stored-return rewrite of a test
/// written on a later line keeps the stream's lines in order, so the unit's
/// other statements keep their typed occurrences: two identical member
/// stores on one line are told apart (rule 10t) in the same body. Before the
/// card the rewritten `if` stood on its own line ahead of the moved call's,
/// every occurrence of the unit was declined and the stores refused.
#[test]
fn a_rewritten_unit_keeps_its_typed_occurrences() {
    if !clang_available() {
        return;
    }
    let outcome = run("struct S { struct { int x; } in; };\n\
         void subject(struct S *s)\n\
         {\n\
           void *p = q_alloc();\n\
           int rc;\n\
           rc = rp_take(p);\n\
           if (rc != 0)\n\
             q_free(p);\n\
           s->in.x = 1; s->in.x = 1;\n\
         }");
    assert!(outcome.safe(), "{outcome:?}");
    // The rewrite's own reading is unchanged on a later line too.
    let outcome = run("void subject(void)\n\
         {\n\
           void *p = q_alloc();\n\
           int rc;\n\
           rc = rp_take(p);\n\
           if (rc == 0)\n\
             return;\n\
           q_free(p);\n\
         }");
    assert!(outcome.safe(), "{outcome:?}");
}

/// Card RELATIONAL-INIT-DECLARATOR (review
/// `docs/reviews/ats2-composable-contracts-2026-12-01`, §1, acceptance case
/// 2): the same `rp_take` test spelled three ways. Each row is `(direct test,
/// assignment form, initialized declaration)`.
const THREE_SPELLINGS: [(&str, &str, &str); 3] = [
    (
        "void subject(void) { void *p = q_alloc(); if (rp_take(p) != 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); int rc; rc = rp_take(p); if (rc != 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); int rc = rp_take(p); if (rc != 0) q_free(p); }",
    ),
    (
        "void subject(void) { void *p = q_alloc(); if (rp_take(p) == 0) return; q_free(p); }",
        "void subject(void) { void *p = q_alloc(); int rc; rc = rp_take(p); if (rc == 0) return; q_free(p); }",
        "void subject(void) { void *p = q_alloc(); int rc = rp_take(p); if (rc == 0) return; q_free(p); }",
    ),
    // A violation candidate on the consumed edge, in every spelling read.
    (
        "void subject(void) { void *p = q_alloc(); if (rp_take(p) == 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); int rc; rc = rp_take(p); if (rc == 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); int rc = rp_take(p); if (rc == 0) q_free(p); }",
    ),
];

/// The acceptance case's near misses: every one keeps a refusal in both the
/// assignment and the declaration spelling.
const NEAR_MISSES: [&str; 10] = [
    // A reassigned result.
    "void subject(void) { void *p = q_alloc(); int rc = rp_take(p); rc = 0; if (rc != 0) q_free(p); }",
    "void subject(void) { void *p = q_alloc(); int rc = rp_take(p); if ((rc = 1) != 0) q_free(p); }",
    // A lost correlation: a copy tested after the original changed.
    "void subject(void) { void *p = q_alloc(); int rc = rp_take(p); int copy = rc; rc = 1; if (copy != 0) q_free(p); }",
    // A guard spanning both return classes.
    "void subject(void) { void *p = q_alloc(); int rc = rp_take(p); if (rc >= 0) q_free(p); }",
    "void subject(void) { void *p = q_alloc(); int rc; rc = rp_take(p); if (rc >= 0) q_free(p); }",
    // Independent disjoint work between the call and the test.
    "void subject(void) { void *p = q_alloc(); int x; int rc = rp_take(p); x = 0; if (rc != 0) q_free(p); (void)x; }",
    "void subject(void) { void *p = q_alloc(); int x; int rc; rc = rp_take(p); x = 0; if (rc != 0) q_free(p); (void)x; }",
    // A second declarator, a cast, arithmetic around the call.
    "void subject(void) { void *p = q_alloc(); int a = 0, rc = rp_take(p); if (rc != 0) q_free(p); (void)a; }",
    "void subject(void) { void *p = q_alloc(); int rc = (int)rp_take(p); if (rc != 0) q_free(p); }",
    "void subject(void) { void *p = q_alloc(); int rc = rp_take(p) + 0; if (rc != 0) q_free(p); }",
];

/// Rule 11r(10): the initialized declaration reads exactly as the assignment
/// form, verdict and diagnostics alike.
#[test]
fn an_initialized_declaration_tested_next_reads_as_the_assignment() {
    if !clang_available() {
        return;
    }
    for (direct, assigned, declared) in THREE_SPELLINGS {
        let (direct, assigned, declared) = (run(direct), run(assigned), run(declared));
        assert_eq!(direct.status, assigned.status, "{direct:?} {assigned:?}");
        assert_eq!(
            assigned.status, declared.status,
            "{assigned:?} {declared:?}"
        );
        assert_eq!(
            assigned.diagnostics, declared.diagnostics,
            "{assigned:?} {declared:?}"
        );
        assert!(!declared.refused_with(UNTESTED), "{declared:?}");
    }
    // `const`, `long` and a later line read alike too.
    for source in [
        "void subject(void) { void *p = q_alloc(); const int rc = rp_take(p); if (rc != 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); long rc = rp_take(p); if (0 != rc) q_free(p); }",
        "void subject(void)\n{\n  void *p = q_alloc();\n  int rc = rp_take(p);\n  if (rc != 0)\n    q_free(p);\n}",
    ] {
        let outcome = run(source);
        assert!(outcome.safe(), "{source}: {outcome:?}");
    }
    // A type that does not hold every `int` unchanged keeps the refusal.
    for source in [
        "void subject(void) { void *p = q_alloc(); unsigned rc = rp_take(p); if (rc != 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); char rc = rp_take(p); if (rc != 0) q_free(p); }",
        "typedef int status_t; void subject(void) { void *p = q_alloc(); status_t rc = rp_take(p); if (rc != 0) q_free(p); }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "{source}: {outcome:?}");
        assert!(outcome.refused_with(UNTESTED), "{source}: {outcome:?}");
    }
    for source in NEAR_MISSES {
        let outcome = run(source);
        assert!(!outcome.safe(), "{source}: {outcome:?}");
        assert!(outcome.refused_with(UNTESTED), "{source}: {outcome:?}");
    }
}

#[test]
fn a_status_witnessed_out_slot_exists_only_on_success() {
    if !clang_available() {
        return;
    }
    let outcome =
        run("void subject(void) { void *l; if (rp_open_list(\"x\", &l) == 0) rp_free_list(l); }");
    assert!(outcome.safe(), "{outcome:?}");
    let outcome = run(
        "void subject(void) { void *l; int rc; rc = rp_open_list(\"x\", &l); if (rc != 0) return; rp_free_list(l); }",
    );
    assert!(outcome.safe(), "{outcome:?}");
    // The list is owed on success.
    let outcome = run("void subject(void) { void *l; if (rp_open_list(\"x\", &l) == 0) return; }");
    assert_eq!(outcome.status, AnalysisStatus::Unsafe, "{outcome:?}");
    // Without the test, nothing is applied.
    let outcome = run("void subject(void) { void *l; rp_open_list(\"x\", &l); }");
    assert!(outcome.refused_with(UNTESTED), "{outcome:?}");
}

// ---------------------------------------------------------------------------
// The body: exit-specific summaries and the check of a declaration
// ---------------------------------------------------------------------------

#[test]
fn an_exit_specific_summary_is_instantiated_by_the_test() {
    if !clang_available() {
        return;
    }
    let helper = "static int rel(void *p, int c) { if (c) { q_free(p); return 0; } return -1; }\n";
    let outcome = run(&format!(
        "{helper}void subject(int c) {{ void *p = q_alloc(); if (rel(p, c) != 0) q_free(p); }}"
    ));
    assert!(outcome.safe(), "{outcome:?}");
    let outcome = run(&format!(
        "{helper}void subject(int c) {{ void *p = q_alloc(); if (rel(p, c) < 0) q_free(p); }}"
    ));
    assert!(outcome.safe(), "{outcome:?}");
    // Untested, the classes disagree: refused.
    let outcome = run(&format!(
        "{helper}void subject(int c) {{ void *p = q_alloc(); rel(p, c); }}"
    ));
    assert!(outcome.refused_with(UNTESTED), "{outcome:?}");
    // A test the returned values cannot satisfy reaches no class: refused.
    let outcome = run(&format!(
        "{helper}void subject(int c) {{ void *p = q_alloc(); if (rel(p, c) > 0) q_free(p); }}"
    ));
    assert!(!outcome.safe(), "{outcome:?}");
}

#[test]
fn a_helper_with_one_disposition_on_every_exit_stays_ordinary() {
    if !clang_available() {
        return;
    }
    let outcome = run(
        "static int rel(void *p, int c) { q_free(p); if (c) return 0; return -1; }\n\
         void subject(int c) { void *p = q_alloc(); rel(p, c); }",
    );
    assert!(outcome.safe(), "{outcome:?}");
}

#[test]
fn a_helper_returning_anything_but_literals_has_no_exit_specific_summary() {
    if !clang_available() {
        return;
    }
    let outcome = run(
        "static int rel(void *p, int c) { if (c) { q_free(p); return c; } return -1; }\n\
         void subject(int c) { void *p = q_alloc(); if (rel(p, c) != -1) return; q_free(p); }",
    );
    assert!(!outcome.safe(), "{outcome:?}");
}

#[test]
fn a_disposition_its_body_contradicts_is_withdrawn() {
    if !clang_available() {
        return;
    }
    let outcome = run("int rp_contradicted(void *p) { q_free(p); return 0; }\n\
         void subject(void) { void *p = q_alloc(); if (rp_contradicted(p) != 0) q_free(p); }");
    assert!(!outcome.safe(), "{outcome:?}");
    assert!(outcome.refused_with(WITHDRAWN), "{outcome:?}");
    // The same declaration without a body in the unit stands as declared.
    let outcome =
        run("void subject(void) { void *p = q_alloc(); if (rp_contradicted(p) != 0) q_free(p); }");
    assert!(outcome.safe(), "{outcome:?}");
}

#[test]
fn a_disposition_its_body_establishes_stands() {
    if !clang_available() {
        return;
    }
    let outcome = run("extern int ready;\n\
         int rp_take(void *p) { if (!ready) return -1; q_transfer(p); return 0; }\n\
         void subject(void) { void *p = q_alloc(); if (rp_take(p) != 0) q_free(p); }");
    assert!(outcome.safe(), "{outcome:?}");
}

// ---------------------------------------------------------------------------
// The loader
// ---------------------------------------------------------------------------

fn load(declaration: &str) -> Result<ResourceContracts, String> {
    load_resource_contract_sources(&BTreeMap::from([(
        "probe.qcore".to_owned(),
        format!("module contract;\n\n{declaration}\n"),
    )]))
}

fn take(clauses: &str, result: &str) -> String {
    format!(
        "extern fn take(p: ptr<mut, u8>, q: ptr<mut, ptr<mut, u8>>) -> {result}\ncontract {{\n    requires resource_contract_v1;\n{clauses}    ensures normal resource_return_none();\n}};"
    )
}

#[test]
fn the_loader_installs_a_disposition_outside_the_function_map() {
    let contracts = load(&take(
        "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));\n",
        "i32",
    ))
    .expect("loads");
    assert!(contracts.contract("take").is_none());
    let relational = contracts.relational_contract("take").expect("relational");
    assert_eq!(relational.classes.len(), 2);
    qcore_contract::contract_loader::check_source_assumptions(&contracts)
        .expect("the retained text reloads to the same dispositions");
}

#[test]
fn the_loader_refuses_malformed_dispositions() {
    let refused = [
        // Overlapping classes.
        "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(le, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ge, 0, resource_owned(p, nonnull));\n",
        // Not total.
        "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(gt, 0, resource_owned(p, nonnull));\n",
        // Every class agrees: a plain declaration, written plainly.
        "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(eq, 0, resource_owned(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));\n",
        // A parameter both unconditional and conditional.
        "    ensures normal resource_borrowed(q);\n    ensures normal resource_owned(p, nonnull);\n    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));\n",
        // A class that leaves a parameter without a mode.
        "    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));\n    ensures normal resource_on_return(eq, 0, resource_out(q, nonnull));\n",
        // Entry requirements disagree (custody versus none).
        "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_borrowed(p));\n",
        // Nullability of the entry disagrees.
        "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nullable));\n",
        // A stored mode inside a class.
        "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(eq, 0, resource_stored(p, q, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));\n",
    ];
    for clauses in refused {
        assert!(load(&take(clauses, "i32")).is_err(), "{clauses}");
    }
    // A pointer or unit result.
    let clauses = "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));\n";
    for result in ["ptr<mut, u8>", "unit"] {
        assert!(load(&take(clauses, result)).is_err(), "{result}");
    }
    // An unsigned result has no negative value: a class may not name one.
    for result in ["u32", "usize"] {
        assert!(load(&take(clauses, result)).is_ok(), "{result}");
        for (low, high) in [("lt, 0", "ge, 0"), ("eq, -1", "ne, -1")] {
            let split = format!(
                "    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return({low}, resource_consumed(p, nonnull));\n    ensures normal resource_on_return({high}, resource_owned(p, nonnull));\n"
            );
            assert!(load(&take(&split, "i32")).is_ok(), "{split}");
            assert!(load(&take(&split, result)).is_err(), "{result}: {split}");
        }
    }
    // Beside a review marker.
    let marked = take(
        "    requires resource_review_pending(\"unreviewed\");\n    ensures normal resource_borrowed(q);\n    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));\n",
        "i32",
    );
    assert!(load(&marked).is_err());
    // Beside an in-place kind (rule 11v), whose initialiser status is already
    // its own witness: one status is never read twice.
    let in_place = "extern fn init(preg: ptr<mut, u8>, p: ptr<mut, u8>) -> i32\ncontract {\n    requires resource_contract_v1;\n    ensures normal resource_out(preg, nullable);\n    ensures normal resource_kind(preg, regex);\n    ensures normal resource_on_return(eq, 0, resource_consumed(p, nonnull));\n    ensures normal resource_on_return(ne, 0, resource_owned(p, nonnull));\n    ensures normal resource_return_none();\n};";
    let error = load(in_place).expect_err("refused beside an in-place kind");
    assert!(error.contains("in-place kind"), "{error}");
}

// ---------------------------------------------------------------------------
// Card RELATIONAL-STORED-RETURN-OBJECT-TYPE: the object a stored return is
// tested through
// ---------------------------------------------------------------------------

/// The object types the probe stores a disposition callee's `int` result in,
/// each spelled directly and through a typedef. Each has the same width and
/// signedness on LP64 and LLP64 (`char` 8 bits, `short` 16, `int` and
/// `unsigned` 32, `long long` 64) except `long`, which is at least as wide as
/// `int` and signed on both, so no row's expectation depends on the data
/// model. Plain `char`'s signedness is the target's; no row reads it, since
/// both signednesses lose values of `int`.
const OBJECT_TYPES: [&str; 11] = [
    "char",
    "signed char",
    "unsigned char",
    "short",
    "unsigned short",
    "unsigned",
    "_Bool",
    "long long",
    "int",
    "long",
    "signed",
];

/// The tests whose classes a converted value can confuse, as `(callee, test
/// with `X` for the tested operand, tail)`: nonzero against 0 (`rp_take`),
/// and classes split at 0 (`rp_release_on_error`).
const OBJECT_TESTS: [(&str, &str, &str); 3] = [
    ("rp_take", "if (X != 0) q_free(p);", ""),
    ("rp_release_on_error", "if (X < 0) return;", " q_free(p);"),
    ("rp_release_on_error", "if (X >= 0) q_free(p);", ""),
];

/// The probe's sources for one object type, each row `(label, typedef,
/// form, source)`: the stored-return spelling, the written assignment and
/// the initialized declaration, directly and through a typedef.
fn object_type_sources(object: &str) -> Vec<(String, bool, &'static str, String)> {
    let mut rows = Vec::new();
    for (typedef, spelled) in [(false, object.to_owned()), (true, "q_obj_t".to_owned())] {
        let prelude = if typedef {
            format!("typedef {object} q_obj_t; ")
        } else {
            String::new()
        };
        for (callee, test, tail) in OBJECT_TESTS {
            let stored = test.replace('X', "rc");
            let written = test.replace('X', &format!("(rc = {callee}(p))"));
            for (form, body) in [
                (
                    "stored",
                    format!("{spelled} rc; rc = {callee}(p); {stored}{tail}"),
                ),
                ("written", format!("{spelled} rc; {written}{tail}")),
                (
                    "declared",
                    format!("{spelled} rc = {callee}(p); {stored}{tail}"),
                ),
            ] {
                let source =
                    format!("{prelude}void subject(void) {{ void *p = q_alloc(); {body} }}");
                let label = format!(
                    "{object}{} {form}: {source}",
                    if typedef { " (typedef)" } else { "" }
                );
                rows.push((label, typedef, form, source));
            }
        }
    }
    rows
}

/// Rule 11r(11). At the base (the probe, `b1e59e9bc`) the stored-return and
/// written-assignment forms read every object type alike, `Safe` on all 132
/// rows, including the narrower, unsigned and `_Bool` objects whose converted
/// value can select the other class (`char rc` holds 0 for a returned 256;
/// `unsigned rc` fails `rc < 0` for a returned -1; `_Bool rc` holds 1 for a
/// returned -1): a false `Safe`. Now an assignment form is read only through
/// an object Clang types as a signed integer type at least as wide as `int`
/// (`int`, `long`, `signed`, `long long`, directly or through a typedef);
/// every other object refuses `relational-untested`, naming its type. The
/// declaration form keeps rule 11r(10)'s lexical check, which asks the same
/// predicate and refuses a typedef name.
#[test]
fn a_stored_return_is_read_only_through_an_object_holding_every_int() {
    if !clang_available() {
        return;
    }
    for object in OBJECT_TYPES {
        let holds = matches!(object, "int" | "long" | "signed" | "long long");
        for (label, typedef, form, source) in object_type_sources(object) {
            let outcome = run(&source);
            let read = holds && !(form == "declared" && typedef);
            if read {
                assert!(outcome.safe(), "{label}: {outcome:?}");
                continue;
            }
            assert!(!outcome.safe(), "{label}: {outcome:?}");
            assert!(outcome.refused_with(UNTESTED), "{label}: {outcome:?}");
            if form != "declared" {
                assert!(
                    outcome
                        .unsupported
                        .iter()
                        .any(|d| d.contains("of type `") && d.contains("return type `int`")),
                    "{label}: {outcome:?}"
                );
            }
        }
    }
}

/// An unsigned result is tested only where the C comparison and the declared
/// classes agree: against no negative constant, and through an object that
/// holds every value of the result.
#[test]
fn an_unsigned_return_code_is_read_only_where_the_test_is_exact() {
    if !clang_available() {
        return;
    }
    let declare = |name: &str, consumed: &str, owned: &str| {
        format!(
            "extern fn {name}(p: ptr<mut, u8>) -> usize\ncontract {{\n    requires resource_contract_v1;\n    ensures normal resource_on_return({consumed}, resource_consumed(p, nonnull));\n    ensures normal resource_on_return({owned}, resource_owned(p, nonnull));\n    ensures normal resource_return_none();\n}};\n"
        )
    };
    let contracts = load_resource_contract_sources(&BTreeMap::from([
        (
            "q_base.qcore".to_owned(),
            include_str!("fixtures/contracts/q_base.qv").to_owned(),
        ),
        (
            "unsigned.qcore".to_owned(),
            format!(
                "module contract;\n{}{}",
                declare("u_take", "eq, 0", "ne, 0"),
                declare("u_five", "lt, 5", "ge, 5")
            ),
        ),
    ]))
    .expect("unsigned dispositions load");
    for (body, safe) in [
        ("if (u_take(p) != 0) q_free(p);", true),
        ("if (u_five(p) >= 5) q_free(p);", true),
        ("size_t rc; rc = u_take(p); if (rc != 0) q_free(p);", true),
        // Always true in C: `-1` is converted to the largest value.
        ("if (u_take(p) <= -1) q_free(p);", false),
        ("if (u_five(p) == -1) q_free(p);", false),
        ("if (u_take(p) > -1) return; q_free(p);", false),
        ("size_t rc; rc = u_take(p); if (rc <= -1) q_free(p);", false),
        // The object drops bits or turns large values negative.
        ("int rc; rc = u_take(p); if (rc != 0) q_free(p);", false),
        (
            "unsigned rc; rc = u_take(p); if (rc != 0) q_free(p);",
            false,
        ),
        (
            "long long rc; rc = u_five(p); if (rc < 5) return; q_free(p);",
            false,
        ),
    ] {
        let source = format!(
            "typedef __SIZE_TYPE__ size_t; void *q_alloc(void); void q_free(void *p); size_t u_take(void *p); size_t u_five(void *p); void subject(void) {{ void *p = q_alloc(); {body} }}"
        );
        let outcome = analyze_unrestricted_c11(
            &C11TranslationUnit {
                source: &source,
                ..Default::default()
            },
            "subject",
            &contracts,
        )
        .expect("Clang reads the source");
        let row = &summary_of(&outcome).expect("a summary").functions["subject"];
        let expected = if safe {
            AnalysisStatus::Safe
        } else {
            AnalysisStatus::Unknown
        };
        assert_eq!(row.status, expected, "{body}: {row:?}");
    }
}

/// Rule 11r(11) keeps every refusal the assignment forms had: a reassigned
/// or untested store, a guard spanning both classes and a test of another
/// object all still refuse with an admitted type, and the violation
/// candidate is still found through an admitted object.
#[test]
fn an_admitted_object_keeps_the_assignment_forms_reading() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { void *p = q_alloc(); long long rc; rc = rp_take(p); rc = 0; if (rc != 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); long rc; if ((rc = rp_take(p)) >= 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); int rc; long other = 0; rc = rp_take(p); if (other != 0) q_free(p); }",
    ] {
        let outcome = run(source);
        assert!(!outcome.safe(), "{source}: {outcome:?}");
        assert!(outcome.refused_with(UNTESTED), "{source}: {outcome:?}");
    }
    for source in [
        "typedef long long q_wide_t; void subject(void) { void *p = q_alloc(); q_wide_t rc; rc = rp_take(p); if (rc == 0) q_free(p); }",
        "void subject(void) { void *p = q_alloc(); long rc; if ((rc = rp_take(p)) == 0) q_free(p); }",
    ] {
        let outcome = run(source);
        assert_eq!(
            outcome.status,
            AnalysisStatus::Unsafe,
            "{source}: {outcome:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Card HANDOFF-STORED-RETURN-OBJECT-TYPE (gateway rule 12m amended): rule
// 12m's direct-call hand-off reading of a stored or written return
// ---------------------------------------------------------------------------

/// Two synthetic hand-off declarations (trusted test assumptions: a `Safe`
/// here is `Safe` over them and promotes nothing). `hx_poll` hands `op` to
/// its callback on every result but `HX_PASS` (0); `hx_keep` on `HX_HANDLED`
/// (1) only. Both return `int` on every model: their result type
/// `hx_res_t` has a negative enumerator, so its compatible type is `int`
/// under the Itanium and the MSVC ABI alike, and the contract says `i32`.
const HANDOFF_CONTRACTS: &str = "\
module contract;

alias #HX_PASS = @HX_PASS;

extern fn hx_poll(q: ptr<mut, u8>, op: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_owned(op, nonnull);
    ensures normal resource_return_none();
    quant live #op: #owner |-> #callback when #result != #HX_PASS;
};

extern fn hx_keep(q: ptr<mut, u8>, op: ptr<mut, u8>) -> i32
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(q);
    ensures normal resource_owned(op, nonnull);
    ensures normal resource_return_none();
    quant live #op: #owner |-> #callback when #result == @HX_HANDLED;
};
";

const HANDOFF_DECLARATIONS: &str = "\
void *q_alloc(void); void q_free(void *p);
typedef enum { HX_ERR = -1, HX_PASS = 0, HX_HANDLED = 1 } hx_res_t;
hx_res_t hx_poll(void *q, void *op);
hx_res_t hx_keep(void *q, void *op);
";

fn handoff_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "q_base.qcore".to_owned(),
            include_str!("fixtures/contracts/q_base.qv").to_owned(),
        ),
        ("handoff_object.qv".to_owned(), HANDOFF_CONTRACTS.to_owned()),
    ]))
    .expect("the hand-off object fixture contracts load")
}

fn run_handoff(source: &str) -> Outcome {
    let text = format!("{HANDOFF_DECLARATIONS}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &handoff_contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = summary_of(&outcome)
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("no row for `subject`: {outcome:?}"));
    Outcome {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
        located: result
            .diagnostics
            .iter()
            .map(|d| (format!("{:?}", d.kind), d.line))
            .collect(),
        unsupported: result
            .diagnostics
            .iter()
            .filter_map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                _ => None,
            })
            .collect(),
    }
}

/// The objects the probe stores a hand-off result in: rule 11r(11)'s object
/// types and the result's own type `hx_res_t`.
const HANDOFF_OBJECTS: [&str; 11] = [
    "char",
    "signed char",
    "unsigned char",
    "short",
    "unsigned short",
    "unsigned",
    "_Bool",
    "int",
    "long",
    "long long",
    "hx_res_t",
];

/// `(callee, test with X for the tested operand, tail)`: the tests that
/// agree with each guard, and the tests a converted value confuses.
const HANDOFF_TESTS: [(&str, &str, &str); 9] = [
    ("hx_poll", "if (@ == HX_PASS) q_free(op);", ""),
    ("hx_poll", "if (@ == 0) q_free(op);", ""),
    ("hx_poll", "if (@ != 0) return;", " q_free(op);"),
    ("hx_poll", "if (@ < 0) return;", " q_free(op);"),
    ("hx_poll", "if (@ >= 0) q_free(op);", ""),
    ("hx_poll", "if (@ == -1) return;", " q_free(op);"),
    ("hx_keep", "if (@ == HX_HANDLED) return;", " q_free(op);"),
    ("hx_keep", "if (@ != 1) q_free(op);", ""),
    (
        "hx_keep",
        "if (@ == 1) return; if (@ == 0) {}",
        " q_free(op);",
    ),
];

/// Every probe source for one object type, `(label, typedef, scope, form,
/// source)`: a local, a parameter and a file-scope object; the stored
/// return, the written assignment and the initialized declaration (locals
/// only), directly and through a typedef.
fn handoff_sources(object: &str) -> Vec<(String, bool, &'static str, &'static str, String)> {
    let mut rows = Vec::new();
    for (typedef, spelled) in [(false, object.to_owned()), (true, "hx_obj_t".to_owned())] {
        let prelude = if typedef {
            format!("typedef {object} hx_obj_t; ")
        } else {
            String::new()
        };
        for (callee, test, tail) in HANDOFF_TESTS {
            let stored = test.replace('@', "rc");
            let call = format!("{callee}(q, op)");
            let written = test
                .replacen('@', &format!("(rc = {call})"), 1)
                .replace('@', "rc");
            for scope in ["local", "parameter", "global"] {
                let (outer, params, local) = match scope {
                    "local" => (
                        String::new(),
                        "void *q".to_owned(),
                        format!("{spelled} rc; "),
                    ),
                    "parameter" => (
                        String::new(),
                        format!("void *q, {spelled} rc"),
                        String::new(),
                    ),
                    _ => (
                        format!("{spelled} rc; "),
                        "void *q".to_owned(),
                        String::new(),
                    ),
                };
                let mut forms = vec![
                    ("stored", format!("{local}rc = {call}; {stored}{tail}")),
                    ("written", format!("{local}{written}{tail}")),
                ];
                if scope == "local" {
                    forms.push(("declared", format!("{spelled} rc = {call}; {stored}{tail}")));
                }
                for (form, body) in forms {
                    let source = format!(
                        "{prelude}{outer}void subject({params}) {{ void *op = q_alloc(); {body} }}"
                    );
                    let label = format!(
                        "{object}{} {scope} {form}: {source}",
                        if typedef { " (typedef)" } else { "" }
                    );
                    rows.push((label, typedef, scope, form, source));
                }
            }
        }
    }
    rows
}

/// Rule 12m (amended). The probe (`33445a48d`, on the merged base) found no
/// false `Safe` over these 1,386 rows: rule 12m's reading admitted a stored
/// result only through an object of the result's own type, since the
/// calling body's reading (`direct_admission`) refuses every store Clang
/// writes a conversion into. Now the hand-off reading also asks rule
/// 11r(11)'s Clang reader, under the shared predicate or the identical type,
/// before that reading: every stored result in another object refuses
/// `callback-handoff-direct` naming both types, and the verdicts are the
/// probe's row for row. `Safe` exactly where the object is the result's own
/// type (directly or through a typedef), local or file-scope, stored and
/// tested against the guard's enumerator; no row is `Unsafe`.
///
/// Each object type has one width and signedness on LP64 and LLP64 except
/// plain `long` (signed and at least as wide as `int` on both) and plain
/// `char` (either signedness); no expectation depends on them, since every
/// object other than `hx_res_t` refuses on both models. `hx_res_t` is `int`
/// on both models (it has a negative enumerator), matching its `i32`
/// contract.
#[test]
fn a_stored_handoff_result_is_read_only_through_an_object_of_its_type() {
    if !clang_available() {
        return;
    }
    let mut rows = 0usize;
    for object in HANDOFF_OBJECTS {
        let own = object == "hx_res_t";
        for (label, _, scope, form, source) in handoff_sources(object) {
            rows += 1;
            let outcome = run_handoff(&source);
            assert_ne!(
                outcome.status,
                AnalysisStatus::Unsafe,
                "{label}: {outcome:?}"
            );
            let reached = matches!(scope, "local" | "global") && form == "stored";
            let enumerated = source.contains("== HX_PASS)") || source.contains("== HX_HANDLED)");
            if own && reached && enumerated {
                assert!(outcome.safe(), "{label}: {outcome:?}");
                continue;
            }
            assert!(!outcome.safe(), "{label}: {outcome:?}");
            let constant =
                !(source.contains("< 0") || source.contains(">= 0")) && !source.contains("== -1");
            if !own && reached && constant {
                assert!(
                    outcome
                        .unsupported
                        .iter()
                        .any(|d| d.contains("callback-handoff-direct")
                            && d.contains("of type `")
                            && d.contains("return type `hx_res_t`")),
                    "{label}: {outcome:?}"
                );
            }
        }
    }
    assert_eq!(rows, 1_386);
}

// ---------------------------------------------------------------------------
// Card RELATIONAL-REFUSAL-PROVISIONAL-LEAK (gateway rule 11r(12), rule 12m
// amended): a refused test withholds the call's custody effect
// ---------------------------------------------------------------------------

/// The route a vector runs on: rule 11r's `rp_*` declarations or rule 12m's
/// hand-off declarations.
#[derive(Clone, Copy, Debug)]
enum Route {
    Relational,
    HandOff,
}

/// `(label, route, source, status, leak acquisitions)`: every statement on
/// its own line, as the acceptance fixtures write them (a one-line body put
/// the brace-less `q_free(p)` on the test's line, where the refused hand-on
/// rule already read it). A leak is named by its acquisition's marker
/// comment and compared by its distance from the refusal's line (`T`),
/// never by a written line number. Row for row the
/// `refusalVectors` of `QCore.RelationalRefusalLeak`.
const REFUSAL_VECTORS: [(&str, Route, &str, AnalysisStatus, &[&str]); 19] = [
    (
        "char-stored",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n char rc;\n rc = rp_take(p);\n if (rc != 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "unsigned-stored",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n unsigned rc;\n rc = rp_take(p);\n if (rc != 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "bool-stored",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n _Bool rc;\n rc = rp_take(p);\n if (rc != 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "unsigned-written",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n unsigned rc;\n if ((rc = rp_take(p)) != 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "unsigned-release-on-error",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n unsigned rc;\n rc = rp_release_on_error(p);\n if (rc < 0)\n return;\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "spanning-stored",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n int rc;\n rc = rp_take(p);\n if (rc >= 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "spanning-direct",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n if (rp_take(p) >= 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "spanning-direct-split-lines",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n if (\n rp_take(\n p)\n >= 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "double-release-after",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n if (rp_take(p) >= 0)\n q_free(p);\n q_free(p);\n}",
        AnalysisStatus::Unsafe,
        &[],
    ),
    (
        "other-object-leaks",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n void *x = q_alloc(); /* X */\n unsigned rc;\n rc = rp_take(p); /* T */\n if (rc != 0)\n q_free(p);\n}",
        AnalysisStatus::Unsafe,
        &["X"],
    ),
    (
        "char-declared",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n char rc = rp_take(p);\n if (rc != 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "reassigned",
        Route::Relational,
        "void subject(void) {\n void *p = q_alloc(); /* P */\n int rc = rp_take(p);\n rc = 0;\n if (rc != 0)\n q_free(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "untested-return-beside-a-leak",
        Route::Relational,
        "int subject(int k) {\n void *p = q_alloc(); /* P */\n if (k)\n return rp_take(p); /* T */\n return -1;\n}",
        AnalysisStatus::Unsafe,
        &["P"],
    ),
    (
        "untested-return",
        Route::Relational,
        "int subject(void) {\n void *p = q_alloc(); /* P */\n return rp_take(p);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "clean-path-rejoining-keeps-its-leak",
        Route::Relational,
        "void subject(int k) {\n void *p = q_alloc(); /* P */\n if (k) {\n if (rp_take(p) >= 0) /* T */\n q_free(p);\n }\n}",
        AnalysisStatus::Unsafe,
        &["P"],
    ),
    (
        "handoff-unsigned-char-stored",
        Route::HandOff,
        "void subject(void *q) {\n void *op = q_alloc(); /* P */\n unsigned char rc;\n rc = hx_poll(q, op);\n if (rc == HX_PASS)\n q_free(op);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "handoff-unsigned-char-kept-on-return",
        Route::HandOff,
        "void subject(void *q) {\n void *op = q_alloc(); /* P */\n unsigned char rc;\n rc = hx_poll(q, op);\n if (rc != 0)\n return;\n q_free(op);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "handoff-int-stored",
        Route::HandOff,
        "void subject(void *q) {\n void *op = q_alloc(); /* P */\n int rc;\n rc = hx_poll(q, op);\n if (rc == HX_PASS)\n q_free(op);\n}",
        AnalysisStatus::Unknown,
        &[],
    ),
    (
        "handoff-own-type",
        Route::HandOff,
        "void subject(void *q) {\n void *op = q_alloc(); /* P */\n hx_res_t rc;\n rc = hx_poll(q, op);\n if (rc == HX_PASS)\n q_free(op);\n}",
        AnalysisStatus::Safe,
        &[],
    ),
];

/// The analysed line of `marker`'s comment in the vector's whole unit.
fn marked_line(unit: &str, marker: &str) -> usize {
    let needle = format!("/* {marker} */");
    unit.lines()
        .position(|line| line.contains(&needle))
        .map(|index| index + 1)
        .unwrap_or_else(|| panic!("no marker {needle}"))
}

/// Rule 11r(12) and rule 12m (amended). Before the card every refused
/// rule 11r or 12m test with a line of its own (the acceptance fixtures'
/// layout) left the call's actuals live past a call of unknown effect, and
/// the row read provisional `Unsafe` with a `leak` leaf on the refused edges:
/// the ten refused assignment-form `object_*` fixtures, both spanning guards,
/// and the hand-off rows whose stored object rule 12m refuses (the probe;
/// the one-line sources above in this file never showed it). Now such a
/// row is `Unknown` with the refusal as its leaf. A violation that does not
/// rest on the refused call's effect stays: a second release after the
/// test, another object's leak, and a leak on a path that never reaches the
/// refused call, here one that rejoins the refused path before the exit
/// (`clean-path-rejoining-keeps-its-leak`). The admitted reading is
/// unchanged (`handoff-own-type` stays `Safe`), and every refused row keeps
/// its refusal.
#[test]
fn a_refused_test_withholds_the_calls_custody_effect() {
    if !clang_available() {
        return;
    }
    for (label, route, source, status, leaks) in REFUSAL_VECTORS {
        let (outcome, unit) = match route {
            Route::Relational => (run(source), format!("{DECLARATIONS}\n{source}\n")),
            Route::HandOff => (
                run_handoff(source),
                format!("{HANDOFF_DECLARATIONS}\n{source}\n"),
            ),
        };
        assert_eq!(outcome.status, status, "{label}: {outcome:?}");
        // The leak lines, measured from the refusal's own line (`T`): the
        // analyser numbers the preprocessed unit, so only differences are
        // compared, and never a written line number.
        let refusal_line = outcome
            .located
            .iter()
            .find(|(kind, _)| kind.starts_with("Unsupported "))
            .map(|(_, line)| *line);
        let mut found = outcome
            .diagnostics
            .iter()
            .filter_map(|d| {
                let line = d
                    .strip_prefix("Leak { acquisition_line: ")?
                    .strip_suffix(" }")?
                    .parse::<isize>()
                    .ok()?;
                let anchor = refusal_line.expect("a leak beside a refusal") as isize;
                Some(line - anchor)
            })
            .collect::<Vec<_>>();
        found.sort_unstable();
        let mut expected = leaks
            .iter()
            .map(|marker| marked_line(&unit, marker) as isize - marked_line(&unit, "T") as isize)
            .collect::<Vec<_>>();
        expected.sort_unstable();
        assert_eq!(found, expected, "{label}: {outcome:?}");
        if status != AnalysisStatus::Safe {
            assert!(
                outcome.refused_with(UNTESTED) || outcome.refused_with("callback-handoff-direct"),
                "{label}: {outcome:?}"
            );
        }
        if label == "double-release-after" {
            assert!(outcome.has("DoubleRelease"), "{label}: {outcome:?}");
        }
    }
}

// ---------------------------------------------------------------------------
// Card FQ-49 (follow-up FB-THREAD-POOL-FLUSH-SIGNATURE-DRIFT): the production
// disposition of `flb_output_thread_pool_flush` against its call shape
// ---------------------------------------------------------------------------

/// The production module, as the provider ships it, beside the `q_*` family.
fn pool_flush_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([
        (
            "q_base.qcore".to_owned(),
            include_str!("fixtures/contracts/q_base.qv").to_owned(),
        ),
        (
            "flb_output_thread.qcore".to_owned(),
            include_str!(
                "../../../providers/quirin-provider-fluent-bit/contracts/fluent_bit/flb_output_thread.qv"
            )
            .to_owned(),
        ),
    ]))
    .expect("the production flb_output_thread.qv loads")
}

/// The one-formal prototype of Fluent Bit 1a9b0d532 and 26af7778.
const POOL_FLUSH_DISPATCH: &str = "\
void *q_alloc(void); void q_free(void *p);
struct flb_output_dispatch;
int flb_output_thread_pool_flush(struct flb_output_dispatch *dispatch);
";

/// The three-formal prototype of Fluent Bit 046accf6 and 66910c10.
const POOL_FLUSH_THREE_FORMALS: &str = "\
void *q_alloc(void); void q_free(void *p);
struct flb_task; struct flb_output_instance; struct flb_config;
int flb_output_thread_pool_flush(struct flb_task *task,
                                 struct flb_output_instance *out_ins,
                                 struct flb_config *config);
";

fn run_pool_flush(prototype: &str, source: &str) -> Outcome {
    let text = format!("{prototype}\n{source}\n");
    let outcome = analyze_unrestricted_c11(
        &C11TranslationUnit {
            source: &text,
            ..Default::default()
        },
        "subject",
        &pool_flush_contracts(),
    )
    .unwrap_or_else(|error| panic!("fixture rejected by Clang: {error:?}\n{text}"));
    if let UnrestrictedLegacyResult::Safe(certificate) = &outcome {
        check_legacy_safety_certificate(certificate).expect("a Safe result rechecks");
    }
    let result = summary_of(&outcome)
        .and_then(|summary| summary.functions.get("subject"))
        .unwrap_or_else(|| panic!("no row for `subject`: {outcome:?}"));
    Outcome {
        status: result.status,
        diagnostics: result
            .diagnostics
            .iter()
            .map(|d| format!("{:?}", d.kind))
            .collect(),
        located: Vec::new(),
        unsupported: result
            .diagnostics
            .iter()
            .filter_map(|d| match &d.kind {
                LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
                _ => None,
            })
            .collect(),
    }
}

/// `flb_output_task_flush`'s shape at 1a9b0d532 (`src/flb_output.c:871-884`):
/// the stored result is tested against `-1` and the dispatch destroyed there.
#[test]
fn the_pool_flush_disposition_keeps_the_dispatch_only_on_minus_one() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct flb_output_dispatch *d = q_alloc(); int ret; \
         ret = flb_output_thread_pool_flush(d); if (ret == -1) { q_free(d); return; } }",
        "void subject(void) { struct flb_output_dispatch *d = q_alloc(); \
         if (flb_output_thread_pool_flush(d) != -1) return; q_free(d); }",
    ] {
        let outcome = run_pool_flush(POOL_FLUSH_DISPATCH, source);
        assert!(outcome.safe(), "{source}: {outcome:?}");
    }
}

#[test]
fn the_pool_flush_disposition_refuses_every_violating_or_untested_caller() {
    if !clang_available() {
        return;
    }
    // Destroyed on the edge where the worker's queue took it.
    let outcome = run_pool_flush(
        POOL_FLUSH_DISPATCH,
        "void subject(void) { struct flb_output_dispatch *d = q_alloc(); \
         if (flb_output_thread_pool_flush(d) != -1) q_free(d); }",
    );
    assert_eq!(outcome.status, AnalysisStatus::Unsafe, "{outcome:?}");
    // Kept on `-1` and never destroyed.
    let outcome = run_pool_flush(
        POOL_FLUSH_DISPATCH,
        "void subject(void) { struct flb_output_dispatch *d = q_alloc(); \
         if (flb_output_thread_pool_flush(d) == -1) return; }",
    );
    assert_eq!(outcome.status, AnalysisStatus::Unsafe, "{outcome:?}");
    assert!(outcome.has("Leak"), "{outcome:?}");
    // The result discarded: the join of the classes refuses.
    let outcome = run_pool_flush(
        POOL_FLUSH_DISPATCH,
        "void subject(void) { struct flb_output_dispatch *d = q_alloc(); \
         flb_output_thread_pool_flush(d); }",
    );
    assert!(!outcome.safe(), "{outcome:?}");
    assert!(outcome.refused_with(UNTESTED), "{outcome:?}");
    // `== 0` does not separate the classes: `ne -1` holds 0 and every other
    // value but -1, so the false edge reaches both.
    let outcome = run_pool_flush(
        POOL_FLUSH_DISPATCH,
        "void subject(void) { struct flb_output_dispatch *d = q_alloc(); \
         if (flb_output_thread_pool_flush(d) == 0) return; q_free(d); }",
    );
    assert!(!outcome.safe(), "{outcome:?}");
}

/// The declared-ABI check (C04.1) withdraws the one-formal declaration in a
/// unit whose prototype has the three formals of 046accf6, so the correctly
/// tested caller is no longer Safe there: the declaration never applies to a
/// signature it does not name.
#[test]
fn the_pool_flush_declaration_is_withdrawn_under_the_three_formal_prototype() {
    if !clang_available() {
        return;
    }
    let outcome = run_pool_flush(
        POOL_FLUSH_THREE_FORMALS,
        "void subject(void) { void *d = q_alloc(); int ret; \
         ret = flb_output_thread_pool_flush(d, d, d); if (ret == -1) { q_free(d); return; } }",
    );
    assert!(!outcome.safe(), "{outcome:?}");
    assert!(
        outcome.refused_with("abi-arity-disagreement") || outcome.has("abi-arity-disagreement"),
        "{outcome:?}"
    );
}
