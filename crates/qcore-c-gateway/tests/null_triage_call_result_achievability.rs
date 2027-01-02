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

//! Card `NULL-TRIAGE-CALL-RESULT-ACHIEVABILITY`:
//! fail-closed conformance controls for null-dereference triage when a path
//! stops at an integer call result whose returned values have no achievability
//! proof (only a sound type or declared bound).
//!
//! Negative fail-closed controls:
//! 1. Dereferencing a nullable pointer (`p = 0`) under an unconstrained
//!    `if (rc == 0)` branch over `int rc = check_ready(s);` without `if (!p)`
//!    stays `Unknown` (`triage = unresolved`, never `Safe` and never a
//!    fabricated `finding`).
//! 2. Dereferencing a nullable pointer (`p = 0`) under an unconstrained
//!    `if (rc > 0)` branch over `int rc = check_ready(s);` without `if (!p)`
//!    stays `Unknown` (`triage = unresolved`, never `Safe`).
//! 3. Dereferencing a nullable allocator result (`p = nd_alloc(...)`) under
//!    `if (rc == 0)` without `if (!p)` stays `Unknown` (`triage = unresolved`,
//!    never `Safe`).
//! 4. Providing a declared `nonnull_result_range(0, 10)` bound on
//!    `check_ready` that still admits both `rc == 0` and `rc != 0` without
//!    achievability evidence keeps the candidate `unresolved` and `Unknown`
//!    (never `Safe` and never a fabricated `finding`).
//! 5. Switching on an unconstrained call result (`switch (rc) { case 0: ... }`)
//!    before dereferencing a nullable pointer stays `Unknown`
//!    (`triage = unresolved`, never `Safe`).
//!
//! Positive controls:
//! 6. Adding an explicit null guard (`if (!p) return 0;`) inside
//!    `if (rc == 0)` before `p->val` certifies `Safe`.
//! 7. Adding an explicit null guard (`if (!p) return 0;`) before the
//!    call-result branch certifies `Safe`.
//! 8. Providing a declared `nonnull_result_range(1, 10)` bound on
//!    `check_ready` that strictly excludes `rc == 0` proves the `rc == 0` path
//!    `infeasible` and certifies `Safe`.
//!
//! Lean parity: `QCore.NullTriageCallResultAchievability`
//! (`proof/AuditNullTriageCallResultAchievability.lean`).
//!
//! All C fixtures are strictly LLP64-safe (using `__SIZE_TYPE__` rather than
//! `size_t`/`unsigned long`, no plain `long` at contract positions, no
//! `typedef enum`, no `#include`). Synthetic trusted test contracts use the
//! `.qv` extension.

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_c_gateway::null_deref::{NullFunctionRow, NullUnitReport};
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_contract::contract_loader::load_resource_contract_sources;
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

// LLP64-safe: `__SIZE_TYPE__` matches `usize` on both LP64 Linux and LLP64 Windows.
const DECLARATIONS: &str = "\
struct S { int val; };
void *nd_alloc(__SIZE_TYPE__ n);
int check_ready(struct S *s);
";

const RESOURCE_QV: &str = "module contract;
extern fn nd_alloc(n: usize) -> ptr<mut, u8>
contract {
    requires resource_contract_v1;
    ensures normal resource_borrowed(n);
    ensures normal resource_return_owned(nullable);
};
";

/// A declared bound `[0, 10]` on `check_ready`: admits both `0` and non-zero,
/// so it is a bound only and does not prove achievability of `0`.
const RANGE_0_TO_10_QV: &str = "module contract;
extern fn check_ready(s: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    ensures normal nonnull_result_range(0, 10);
};
";

/// A declared bound `[1, 10]` on `check_ready`: strictly excludes `0`.
const RANGE_1_TO_10_QV: &str = "module contract;
extern fn check_ready(s: ptr<mut, u8>) -> i32
contract {
    requires bounds_contract_v1;
    ensures normal nonnull_result_range(1, 10);
};
";

fn resource() -> ResourceContracts {
    load_resource_contract_sources(&BTreeMap::from([(
        "nd_resource.qv".to_owned(),
        RESOURCE_QV.to_owned(),
    )]))
    .expect("the fixture resource contracts load")
}

fn bounds(text: Option<&str>) -> BoundsContracts {
    match text {
        Some(text) => load_bounds_contract_sources(&BTreeMap::from([(
            "nd_bounds.qv".to_owned(),
            text.to_owned(),
        )]))
        .expect("the fixture bounds contracts load"),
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

fn analyze(source: &str, clauses: Option<&str>) -> NullUnitReport {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = vec!["subject".to_owned()];
    analyze_null_c11(&unit, &functions, &resource(), &bounds(clauses))
        .unwrap_or_else(|error| panic!("fixture rejected: {error}\n{text}"))
}

fn subject_with(source: &str, clauses: Option<&str>) -> NullFunctionRow {
    analyze(source, clauses).functions.remove(0)
}

fn subject(source: &str) -> NullFunctionRow {
    subject_with(source, None)
}

fn statuses(row: &NullFunctionRow) -> Vec<(&str, Option<&str>)> {
    row.triage.iter().map(|t| (t.status, t.class)).collect()
}

const EQ_ZERO_NULL_INIT: &str = "\
int subject(struct S *s) {
    struct S *p = 0;
    int rc = check_ready(s);
    if (rc == 0) {
        return p->val;
    }
    return 0;
}";

const GT_ZERO_NULL_INIT: &str = "\
int subject(struct S *s) {
    struct S *p = 0;
    int rc = check_ready(s);
    if (rc > 0) {
        return p->val;
    }
    return 0;
}";

const EQ_ZERO_NULLABLE_ALLOC: &str = "\
int subject(struct S *s) {
    struct S *p = nd_alloc(sizeof *p);
    int rc = check_ready(s);
    if (rc == 0) {
        return p->val;
    }
    return 0;
}";

const SWITCH_NULL_INIT: &str = "\
int subject(struct S *s) {
    struct S *p = 0;
    int rc = check_ready(s);
    switch (rc) {
    case 0:
        return p->val;
    default:
        return 0;
    }
}";

const EXPLICIT_GUARD_INSIDE_BRANCH: &str = "\
int subject(struct S *s) {
    struct S *p = nd_alloc(sizeof *p);
    int rc = check_ready(s);
    if (rc == 0) {
        if (!p) return 0;
        return p->val;
    }
    return 0;
}";

const EXPLICIT_GUARD_BEFORE_BRANCH: &str = "\
int subject(struct S *s) {
    struct S *p = 0;
    int rc = check_ready(s);
    if (!p) return 0;
    if (rc == 0) {
        return p->val;
    }
    return 0;
}";

#[test]
fn unconstrained_eq_zero_call_result_stays_unresolved_and_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(EQ_ZERO_NULL_INIT);
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
}

#[test]
fn unconstrained_gt_zero_call_result_stays_unresolved_and_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(GT_ZERO_NULL_INIT);
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
}

#[test]
fn nullable_alloc_under_unconstrained_eq_zero_call_result_stays_unresolved_and_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(EQ_ZERO_NULLABLE_ALLOC);
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
    assert_eq!(statuses(&row), vec![("unresolved", None)], "{row:#?}");
    assert!(
        row.triage[0]
            .reason
            .starts_with("an inexact path reaches the dereference NULL"),
        "{row:#?}"
    );
    assert!(row.triage[0].reason.contains("check_ready"), "{row:#?}");
}

#[test]
fn bounded_non_excluding_range_still_stays_unresolved_and_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject_with(EQ_ZERO_NULL_INIT, Some(RANGE_0_TO_10_QV));
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
}

#[test]
fn switch_on_unconstrained_call_result_stays_unresolved_and_non_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(SWITCH_NULL_INIT);
    assert_ne!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.verdict, "Unknown", "{row:#?}");
}

#[test]
fn explicit_null_guard_inside_call_result_branch_certifies_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(EXPLICIT_GUARD_INSIDE_BRANCH);
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert!(row.checks.iter().all(|c| c.outcome == "proved"), "{row:#?}");
}

#[test]
fn explicit_null_guard_before_call_result_branch_certifies_safe() {
    if !clang_available() {
        return;
    }
    let row = subject(EXPLICIT_GUARD_BEFORE_BRANCH);
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert!(
        row.checks
            .iter()
            .all(|c| c.outcome == "proved" || c.outcome == "excluded"),
        "{row:#?}"
    );
}

#[test]
fn declared_range_excluding_branch_arm_certifies_safe() {
    if !clang_available() {
        return;
    }
    let row = subject_with(EQ_ZERO_NULLABLE_ALLOC, Some(RANGE_1_TO_10_QV));
    assert_eq!(statuses(&row), vec![("infeasible", None)], "{row:#?}");
    assert_eq!(row.verdict, "Safe", "{row:#?}");
    assert_eq!(row.checks[0].outcome, "proved", "{row:#?}");
    assert!(
        row.checks[0]
            .proofs
            .contains(&"path-search:infeasible".to_owned()),
        "{row:#?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/null_triage_call_result_achievability.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_triage_call_result_achievability",
        "per-case",
        "null_triage_call_result_achievability",
        &verdict_lock::canonical_contracts_sha256(&[("nd_resource.qv", RESOURCE_QV)]),
        &[
            (
                "unconstrained_eq_zero_call_result_stays_unresolved_and_non_safe",
                unconstrained_eq_zero_call_result_stays_unresolved_and_non_safe as fn(),
            ),
            (
                "unconstrained_gt_zero_call_result_stays_unresolved_and_non_safe",
                unconstrained_gt_zero_call_result_stays_unresolved_and_non_safe as fn(),
            ),
            (
                "nullable_alloc_under_unconstrained_eq_zero_call_result_stays_unresolved_and_non_safe",
                nullable_alloc_under_unconstrained_eq_zero_call_result_stays_unresolved_and_non_safe
                    as fn(),
            ),
            (
                "bounded_non_excluding_range_still_stays_unresolved_and_non_safe",
                bounded_non_excluding_range_still_stays_unresolved_and_non_safe as fn(),
            ),
            (
                "switch_on_unconstrained_call_result_stays_unresolved_and_non_safe",
                switch_on_unconstrained_call_result_stays_unresolved_and_non_safe as fn(),
            ),
            (
                "explicit_null_guard_inside_call_result_branch_certifies_safe",
                explicit_null_guard_inside_call_result_branch_certifies_safe as fn(),
            ),
            (
                "explicit_null_guard_before_call_result_branch_certifies_safe",
                explicit_null_guard_before_call_result_branch_certifies_safe as fn(),
            ),
            (
                "declared_range_excluding_branch_arm_certifies_safe",
                declared_range_excluding_branch_arm_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_triage_call_result_achievability.verdicts.lock"
    ));
}
