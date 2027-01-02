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

//! Card CG16-BOUNDS-UNSUPPORTED-FORMS (gateway rule 11s): conformance boundary
//! for expression and statement forms that the CG16 bounds consumer
//! (`index_extent.rs`, `analyze_bounds_c11`, `check_bounds_report`) does not
//! read or narrow.
//!
//! Negative fail-closed controls (never `Safe`):
//! - Call-indexed fixed-array write (`a[opaque_idx()] = 1;`) stays `Unknown`
//!   with `bounds-unsupported-range`.
//! - Comma-expression index (`a[(i = 1, i)] = 1;`) stays `Unknown` with
//!   `bounds-unsupported-range`.
//! - Conditional-expression index (`a[c ? 0 : 1] = 1;`) and assignment-expression
//!   index (`a[i = 1] = 1;`) stay `Unknown` with `bounds-unsupported-range`.
//! - Bitwise/opaque index expression (`a[x ^ y] = 1;`) stays `Unknown` with
//!   `bounds-unsupported-range`.
//! - `goto`/label, `do ... while` post-test loop, and `switch` control flow
//!   around fixed-array writes stay `Unknown` (never `Safe`).
//! - Multi-dimensional and compound-literal opaque-indexed writes stay `Unknown`
//!   (never `Safe`).
//! - Unread C11 `_Generic` index expression stays `Unknown` with
//!   `bounds-unsupported-form`.
//!
//! Positive controls (`Safe` with report recheck):
//! - Clean fixed-array constant write (`int a[4]; a[1] = 42;`) certifies `Safe`
//!   with `check_bounds_report`.
//! - Clean fixed-array loop-bounded write
//!   (`int a[4]; for (int i = 0; i < 4; i++) { a[i] = 42; }`) certifies `Safe`
//!   with `check_bounds_report`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long`, no
//! `typedef enum`, one `subject` function per `source` string).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::index_extent::{
    BoundsFunctionRow, BoundsUnitReport, analyze_bounds_c11, check_bounds_report, row_verdict,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_contract::bounds_contract::BoundsContracts;
use qcore_core::index_extent::{
    BoundsVerdict, Count, Decision, IndexFact, Refusal, element_access, formation,
};

// LLP64-safe declarations: use __SIZE_TYPE__ instead of unsigned long.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
int opaque_idx(void);
";

fn clang_available() -> bool {
    match qcore_c_gateway::clang_command() {
        Ok(_) => true,
        Err(reason) => {
            assert!(
                std::env::var_os("QCORE_CLANG").is_none(),
                "explicit QCORE_CLANG configuration is invalid: {reason}"
            );
            eprintln!("skipping Clang-dependent test: {reason}");
            false
        }
    }
}

fn analyze(source: &str) -> (BoundsUnitReport, BoundsFunctionRow) {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = vec!["subject".to_owned()];
    let contracts = BoundsContracts::default();
    let report = analyze_bounds_c11(&unit, &functions, &contracts)
        .unwrap_or_else(|error| panic!("bounds consumer refused fixture: {error}\n{text}"));
    check_bounds_report(&report, &unit, &functions, &contracts)
        .expect("bounds report rechecks cleanly");
    let row = report
        .row("subject")
        .unwrap_or_else(|| panic!("`subject` missing from bounds report: {report:#?}"))
        .clone();
    verdict_lock::record_running_case(&text, row.verdict, row.reasons.clone());
    (report, row)
}

fn has_reason(row: &BoundsFunctionRow, code: &str) -> bool {
    row.reasons.iter().any(|r| r.contains(code))
        || row.accesses.iter().any(|a| a.actual.contains(code))
}

// ---------------------------------------------------------------------------
// Pure core decision controls (no Clang required)
// ---------------------------------------------------------------------------

#[test]
fn pure_unsupported_index_never_certifies_in_bounds() {
    assert_eq!(
        element_access(Some(&Count::Const(4)), &IndexFact::Unknown),
        Decision::Undecided(Refusal::UnsupportedRange)
    );
    assert_eq!(
        formation(Some(&Count::Const(4)), &IndexFact::Unknown),
        Decision::Undecided(Refusal::UnsupportedRange)
    );
    assert_eq!(
        element_access(Some(&Count::Const(4)), &IndexFact::Const(1)),
        Decision::InBounds
    );
    assert_eq!(
        element_access(
            Some(&Count::Const(4)),
            &IndexFact::Range {
                lo: 0,
                hi: Count::Const(4),
            }
        ),
        Decision::InBounds
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls (never Safe)
// ---------------------------------------------------------------------------

#[test]
fn call_indexed_fixed_array_write_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(void) { int a[4]; a[opaque_idx()] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-unsupported-range"), "{row:#?}");
}

#[test]
fn comma_expression_index_write_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(void) { int a[4]; int i = 0; a[(i = 1, i)] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-unsupported-range"), "{row:#?}");
}

#[test]
fn conditional_and_assignment_index_writes_stay_unknown() {
    if !clang_available() {
        return;
    }
    let (_, cond_row) = analyze("void subject(int c) { int a[4]; a[c ? 0 : 1] = 1; }");
    assert_eq!(
        row_verdict(&cond_row),
        BoundsVerdict::Unknown,
        "{cond_row:#?}"
    );
    assert_ne!(cond_row.verdict, "Safe");
    assert!(
        has_reason(&cond_row, "bounds-unsupported-range"),
        "{cond_row:#?}"
    );

    let (_, assign_row) = analyze("void subject(void) { int a[4]; int i = 0; a[i = 1] = 1; }");
    assert_eq!(
        row_verdict(&assign_row),
        BoundsVerdict::Unknown,
        "{assign_row:#?}"
    );
    assert_ne!(assign_row.verdict, "Safe");
    assert!(
        has_reason(&assign_row, "bounds-unsupported-range"),
        "{assign_row:#?}"
    );
}

#[test]
fn bitwise_opaque_index_write_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(int x, int y) { int a[4]; a[x ^ y] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-unsupported-range"), "{row:#?}");
}

#[test]
fn goto_label_control_flow_fixed_array_write_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "void subject(int c) { int a[4]; int i = 1; if (c) { goto target; } i = 2; target: a[i] = 1; }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-unsupported-range"), "{row:#?}");
}

#[test]
fn do_while_post_condition_never_guards_first_iteration_write() {
    if !clang_available() {
        return;
    }
    let (_, param_row) =
        analyze("void subject(unsigned int i) { int a[4]; do { a[i] = 1; } while (i < 4); }");
    assert_eq!(
        row_verdict(&param_row),
        BoundsVerdict::Unknown,
        "{param_row:#?}"
    );
    assert_ne!(param_row.verdict, "Safe");
    assert!(
        has_reason(&param_row, "bounds-unsupported-range"),
        "{param_row:#?}"
    );

    let (_, oob_start_row) = analyze(
        "void subject(void) { int a[4]; unsigned int i = 10; do { a[i] = 1; i++; } while (i < 4); }",
    );
    assert_eq!(
        row_verdict(&oob_start_row),
        BoundsVerdict::Unknown,
        "{oob_start_row:#?}"
    );
    assert_ne!(oob_start_row.verdict, "Safe");
    assert!(
        has_reason(&oob_start_row, "bounds-unsupported-range"),
        "{oob_start_row:#?}"
    );
}

#[test]
fn switch_control_flow_fixed_array_write_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze(
        "void subject(int c) { int a[4]; switch (c) { case 0: a[c] = 1; break; default: break; } }",
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-unsupported-range"), "{row:#?}");
}

#[test]
fn multidimensional_and_compound_literal_opaque_writes_stay_unknown() {
    if !clang_available() {
        return;
    }
    let (_, md_row) = analyze("void subject(void) { int m[2][3]; m[opaque_idx()][0] = 1; }");
    assert_eq!(row_verdict(&md_row), BoundsVerdict::Unknown, "{md_row:#?}");
    assert_ne!(md_row.verdict, "Safe");
    assert!(
        has_reason(&md_row, "bounds-unsupported-range"),
        "{md_row:#?}"
    );

    let (_, cl_row) = analyze("void subject(void) { ((int [4]){0})[opaque_idx()] = 1; }");
    assert_eq!(row_verdict(&cl_row), BoundsVerdict::Unknown, "{cl_row:#?}");
    assert_ne!(cl_row.verdict, "Safe");
    assert!(
        has_reason(&cl_row, "bounds-unsupported-range"),
        "{cl_row:#?}"
    );
}

#[test]
fn unread_generic_selection_index_stays_unknown_unsupported_form() {
    if !clang_available() {
        return;
    }
    let (_, row) =
        analyze("void subject(int x) { int a[4]; a[_Generic(x, int: 0, default: 1)] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-unsupported-form"), "{row:#?}");
}

// ---------------------------------------------------------------------------
// Positive controls (Safe with report recheck)
// ---------------------------------------------------------------------------

#[test]
fn fixed_array_clean_constant_write_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(void) { int a[4]; a[1] = 42; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
}

#[test]
fn fixed_array_clean_loop_bounded_write_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) =
        analyze("void subject(void) { int a[4]; for (int i = 0; i < 4; i++) { a[i] = 42; } }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
}

/// Every case above, replayed and pinned by
/// `locks/bounds_unsupported_forms.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "bounds_unsupported_forms",
        "subject",
        "bounds_unsupported_forms",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "pure_unsupported_index_never_certifies_in_bounds",
                pure_unsupported_index_never_certifies_in_bounds as fn(),
            ),
            (
                "call_indexed_fixed_array_write_stays_unknown",
                call_indexed_fixed_array_write_stays_unknown as fn(),
            ),
            (
                "comma_expression_index_write_stays_unknown",
                comma_expression_index_write_stays_unknown as fn(),
            ),
            (
                "conditional_and_assignment_index_writes_stay_unknown",
                conditional_and_assignment_index_writes_stay_unknown as fn(),
            ),
            (
                "bitwise_opaque_index_write_stays_unknown",
                bitwise_opaque_index_write_stays_unknown as fn(),
            ),
            (
                "goto_label_control_flow_fixed_array_write_stays_unknown",
                goto_label_control_flow_fixed_array_write_stays_unknown as fn(),
            ),
            (
                "do_while_post_condition_never_guards_first_iteration_write",
                do_while_post_condition_never_guards_first_iteration_write as fn(),
            ),
            (
                "switch_control_flow_fixed_array_write_stays_unknown",
                switch_control_flow_fixed_array_write_stays_unknown as fn(),
            ),
            (
                "multidimensional_and_compound_literal_opaque_writes_stay_unknown",
                multidimensional_and_compound_literal_opaque_writes_stay_unknown as fn(),
            ),
            (
                "unread_generic_selection_index_stays_unknown_unsupported_form",
                unread_generic_selection_index_stays_unknown_unsupported_form as fn(),
            ),
            (
                "fixed_array_clean_constant_write_certifies_safe",
                fixed_array_clean_constant_write_certifies_safe as fn(),
            ),
            (
                "fixed_array_clean_loop_bounded_write_certifies_safe",
                fixed_array_clean_loop_bounded_write_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/bounds_unsupported_forms.verdicts.lock"));
}
