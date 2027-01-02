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

//! Card `NULL-GRADE-WALK-CORRESPONDENCE`: end-to-end conformance controls for
//! the soundness correspondence between the null-deref walk's `First`
//! abstraction (`crates/qcore-c-gateway/src/null_deref/walk.rs`),
//! `qcore_core::null_deref`, and §L07 `qcore_core::usage::Usage`
//! (`proof/QCore/NullGradeWalkCorrespondence.lean`).
//!
//! All C fixtures are LLP64-safe (`__SIZE_TYPE__` instead of `size_t` /
//! `unsigned long`, no plain `long` at contract positions, no `typedef enum`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::{BTreeMap, BTreeSet};

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::NullFunctionRow;
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;
use qcore_core::null_deref::{
    First, NullVerdict, Nullness, Proof, Source, check, clause_standing, inferred, null_verdict,
    refine,
};
use qcore_core::usage::Usage;
use qcore_schemas::contract::ResourceContracts;

/// Runs the null consumer, and reports each analysed function to the lock replay.
fn analyze_null_c11(
    unit: &C11TranslationUnit<'_>,
    functions: &[String],
    resource: &ResourceContracts,
    bounds: &BoundsContracts,
) -> Result<qcore_c_gateway::null_deref::NullUnitReport, String> {
    let report = qcore_c_gateway::null_deref::analyze_null_c11(unit, functions, resource, bounds)?;
    for row in &report.functions {
        verdict_lock::record_running_case(
            &format!(
                "// function: {}\n// contracts: {resource:?} {bounds:?}\n{}",
                row.function, unit.source
            ),
            row.verdict,
            row.checks
                .iter()
                .map(|check| check.outcome.to_string())
                .collect(),
        );
    }
    Ok(report)
}

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 MSVC.
const DECLARATIONS: &str = "\
struct S { int a; struct S *next; };
void *ng_alloc(__SIZE_TYPE__ n);
void *ng_xalloc(__SIZE_TYPE__ n);
";

const RESOURCE_QV: &str = "module contract;
extern fn ng_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
extern fn ng_xalloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nonnull);
};
";

fn resource_contracts() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "ngwc_resource.qv".to_owned(),
        RESOURCE_QV.to_owned(),
    )]))
    .expect("LLP64-safe fixture resource contracts load")
}

fn bounds_contracts(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "ngwc_bounds.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("fixture bounds contracts load"),
        None => BoundsContracts::default(),
    }
}

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent control: {reason}");
            false
        }
    }
}

fn analyze_subject(source: &str, clauses: Option<&str>) -> NullFunctionRow {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = vec!["subject".to_owned()];
    analyze_null_c11(
        &unit,
        &functions,
        &resource_contracts(),
        &bounds_contracts(clauses),
    )
    .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
    .functions
    .remove(0)
}

fn first_grade(first: First) -> Usage {
    match first {
        First::Dereferenced => Usage::ONE,
        First::Pending | First::Other => Usage::ZERO,
    }
}

#[test]
fn first_and_nullness_join_and_seq_monotonicity_match_l07_usage() {
    let non_null = Nullness::proved(Proof::NonNullResult("declared:ng_xalloc".into()));
    let maybe = Nullness::maybe(Source::Allocation("ng_alloc".into()));

    // Branch join of NonNull with Null or Maybe stays Maybe -> non-Safe.
    for other in [&Nullness::Null, &maybe] {
        let joined = non_null.join(other);
        assert!(!joined.is_non_null(), "join must not upgrade to NonNull");
        let outcome = check(&joined, false);
        assert!(
            !outcome.discharged(),
            "deref of joined pointer must not discharge"
        );
        let (verdict, _) = null_verdict(&[outcome], &[]);
        assert_ne!(verdict, NullVerdict::Safe);
    }

    // Dereference before a later NULL check stays non-Safe even though the
    // later check refines the pointer to NonNull.
    let first_outcome = check(&maybe, false);
    assert!(!first_outcome.discharged());
    let refined = refine(&maybe, true, Proof::Tested(2)).expect("non-null arm feasible");
    let second_outcome = check(&refined, false);
    assert!(second_outcome.discharged());
    let (verdict, _) = null_verdict(&[first_outcome, second_outcome], &[]);
    assert_ne!(verdict, NullVerdict::Safe);

    // Dominating NULL check before dereference certifies Safe.
    let guarded = refine(&maybe, true, Proof::Tested(1)).expect("non-null arm feasible");
    let guarded_outcome = check(&guarded, false);
    assert!(guarded_outcome.discharged());
    let (safe_verdict, _) = null_verdict(&[guarded_outcome], &[]);
    assert_eq!(safe_verdict, NullVerdict::Safe);

    // First join monotonicity: unioning Dereferenced with Pending or Other
    // drops the §L07 Usage lower bound to 0 and keeps inferred == false.
    let deref_only = BTreeSet::from([First::Dereferenced]);
    assert!(inferred(&deref_only));
    assert_eq!(clause_standing(&deref_only), "necessary");
    let deref_grade = deref_only
        .iter()
        .map(|f| first_grade(*f))
        .reduce(Usage::join)
        .expect("non-empty");
    assert!(Usage::RELEVANT.contains(deref_grade));

    for non_deref in [First::Pending, First::Other] {
        let joined_firsts = BTreeSet::from([First::Dereferenced, non_deref]);
        assert!(!inferred(&joined_firsts));
        assert_eq!(clause_standing(&joined_firsts), "stronger-than-necessary");
        let grade = joined_firsts
            .iter()
            .map(|f| first_grade(*f))
            .reduce(Usage::join)
            .expect("non-empty");
        assert_eq!(grade.lower(), 0);
        assert!(!Usage::RELEVANT.contains(grade));
    }

    // First sequencing: test() never erases Dereferenced; dereference() never
    // upgrades Other to Dereferenced.
    assert_eq!(First::Dereferenced.test(), First::Dereferenced);
    assert_eq!(First::Other.dereference(), First::Other);
}

#[test]
fn negative_branch_join_nonnull_and_null_deref_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = analyze_subject(
        "int subject(int flag) {
            struct S *p = ng_xalloc(sizeof *p);
            if (flag) {
                p = (struct S *)0;
            }
            return p->a;
        }",
        None,
    );
    assert_ne!(
        row.verdict, "Safe",
        "branch join of NonNull and Null followed by dereference must stay non-Safe: {row:#?}"
    );
    assert!(
        row.checks
            .iter()
            .any(|c| c.subject == "p" && c.outcome != "proved" && c.outcome != "moved"),
        "expected an undischarged check on joined pointer p: {row:#?}"
    );
}

#[test]
fn negative_branch_join_nonnull_and_maybe_deref_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = analyze_subject(
        "int subject(int flag) {
            struct S *p = ng_xalloc(sizeof *p);
            if (flag) {
                p = ng_alloc(sizeof *p);
            }
            return p->a;
        }",
        None,
    );
    assert_ne!(
        row.verdict, "Safe",
        "branch join of NonNull and Maybe followed by dereference must stay non-Safe: {row:#?}"
    );
    assert!(
        row.checks
            .iter()
            .any(|c| c.subject == "p" && c.outcome != "proved" && c.outcome != "moved"),
        "expected an undischarged check on joined pointer p: {row:#?}"
    );
}

#[test]
fn negative_deref_before_later_null_check_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = analyze_subject(
        "int subject(void) {
            struct S *p = ng_alloc(sizeof *p);
            int v = p->a;
            if (p != (void *)0) {
                v += p->a;
            }
            return v;
        }",
        None,
    );
    assert_ne!(
        row.verdict, "Safe",
        "dereference before a later NULL check must stay non-Safe: {row:#?}"
    );
    assert!(
        !row.checks.is_empty()
            && row.checks[0].outcome != "proved"
            && row.checks[0].outcome != "moved",
        "first dereference before the later check must remain undischarged: {row:#?}"
    );
}

#[test]
fn negative_partial_branch_formal_deref_does_not_infer_precondition_and_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let row = analyze_subject(
        "int subject(struct S *s, int flag) {
            if (flag) {
                return s->a;
            }
            return 0;
        }",
        None,
    );
    assert!(
        row.inferred_preconditions.is_empty(),
        "branch with a Pending exit must not infer quant null-deref: {row:#?}"
    );
    assert_ne!(
        row.verdict, "Safe",
        "unguarded partial-branch dereference of formal must stay non-Safe: {row:#?}"
    );
}

#[test]
fn positive_dominating_null_check_before_deref_certifies_safe() {
    if !clang_available() {
        return;
    }
    let alloc_row = analyze_subject(
        "int subject(void) {
            struct S *p = ng_alloc(sizeof *p);
            if (!p) {
                return -1;
            }
            return p->a;
        }",
        None,
    );
    assert_eq!(
        alloc_row.verdict, "Safe",
        "dominating NULL check on nullable allocation must certify Safe: {alloc_row:#?}"
    );
    assert!(
        alloc_row.checks.iter().all(|c| c.outcome == "proved"),
        "all checks after dominating NULL check must be proved: {alloc_row:#?}"
    );

    let formal_row = analyze_subject(
        "int subject(struct S *s) {
            if (s != (void *)0) {
                return s->a;
            }
            return 0;
        }",
        None,
    );
    assert_eq!(
        formal_row.verdict, "Safe",
        "dominating NULL check on formal must certify Safe: {formal_row:#?}"
    );
    assert!(
        formal_row.inferred_preconditions.is_empty(),
        "tested-first formal must have First::Other and infer no precondition: {formal_row:#?}"
    );
    assert!(
        formal_row.checks.iter().all(|c| c.outcome == "proved"),
        "check under dominating NULL guard must be proved: {formal_row:#?}"
    );
}

#[test]
fn positive_declared_clause_standing_and_unconditional_inference_match_first_grade() {
    if !clang_available() {
        return;
    }
    // Unconditional dereference on every path -> First::Dereferenced -> inferred.
    let inferred_row = analyze_subject("int subject(struct S *s) { return s->a; }", None);
    assert_eq!(
        inferred_row.inferred_preconditions,
        vec!["#s".to_owned()],
        "{inferred_row:#?}"
    );
    assert_eq!(inferred_row.verdict, "Safe", "{inferred_row:#?}");

    // Declared `quant null-deref #s;` on a body that tests first -> First::Other
    // -> `stronger-than-necessary` (lower bound 0 in §L07 Usage), still Safe.
    let clause = "module contract;
extern fn subject(s: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    quant null-deref #s;
};
";
    let declared_row = analyze_subject(
        "int subject(struct S *s) {
            if (!s) {
                return 0;
            }
            return s->a;
        }",
        Some(clause),
    );
    assert_eq!(declared_row.verdict, "Safe", "{declared_row:#?}");
    assert_eq!(declared_row.clause_standing.len(), 1, "{declared_row:#?}");
    assert_eq!(
        declared_row.clause_standing[0].standing, "stronger-than-necessary",
        "{declared_row:#?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/null_grade_walk_correspondence.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_grade_walk_correspondence",
        "per-case",
        "null_grade_walk_correspondence",
        &verdict_lock::canonical_contracts_sha256(&[("ngwc_resource.qv", RESOURCE_QV)]),
        &[
            (
                "first_and_nullness_join_and_seq_monotonicity_match_l07_usage",
                first_and_nullness_join_and_seq_monotonicity_match_l07_usage as fn(),
            ),
            (
                "negative_branch_join_nonnull_and_null_deref_stays_non_safe",
                negative_branch_join_nonnull_and_null_deref_stays_non_safe as fn(),
            ),
            (
                "negative_branch_join_nonnull_and_maybe_deref_stays_non_safe",
                negative_branch_join_nonnull_and_maybe_deref_stays_non_safe as fn(),
            ),
            (
                "negative_deref_before_later_null_check_stays_non_safe",
                negative_deref_before_later_null_check_stays_non_safe as fn(),
            ),
            (
                "negative_partial_branch_formal_deref_does_not_infer_precondition_and_stays_non_safe",
                negative_partial_branch_formal_deref_does_not_infer_precondition_and_stays_non_safe
                    as fn(),
            ),
            (
                "positive_dominating_null_check_before_deref_certifies_safe",
                positive_dominating_null_check_before_deref_certifies_safe as fn(),
            ),
            (
                "positive_declared_clause_standing_and_unconditional_inference_match_first_grade",
                positive_declared_clause_standing_and_unconditional_inference_match_first_grade
                    as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_grade_walk_correspondence.verdicts.lock"
    ));
}
