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

//! Card CG16-BOUNDS-SYMBOLIC-RANGES (gateway rule 11s): conformance boundary
//! for bounds indices outside CG16's bounded value subset
//! (`index_extent.rs`, `analyze_bounds_c11`, `check_bounds_report`).
//!
//! Negative fail-closed controls (never `Safe`):
//! - Unguarded symbolic parameter index (`int a[8]; a[i] = 1;`) stays `Unknown`
//!   with `bounds-unsupported-range`.
//! - Upper-only guarded signed index (`if (i < 8) a[i] = 1;` where signed
//!   `int i` may be negative) stays `Unknown` with `bounds-range-not-contained`.
//! - Lower-only guarded signed index (`if (i >= 0) a[i] = 1;` where `i` may be
//!   `>= 8`) stays `Unknown` with `bounds-range-not-contained`.
//! - Off-by-one / range not contained (`if (i >= 0 && i <= 8) a[i] = 1;`) stays
//!   `Unknown` with `bounds-range-not-contained`.
//! - Non-linear arithmetic index (`a[i * j] = 1;`, both unguarded and with
//!   individually bounded operands) stays `Unknown` with
//!   `bounds-unsupported-range`.
//!
//! Positive controls (`Safe` with report recheck):
//! - Canonical bounded loop (`for (int i = 0; i < 8; i++) a[i] = 1;`) certifies
//!   `Safe`.
//! - Tightly guarded signed index (`if (i >= 0 && i < 8) a[i] = 1;`) certifies
//!   `Safe`.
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
    BoundsVerdict, Count, Decision, IndexFact, Refusal, element_access, narrow,
};

// LLP64-safe declarations: use __SIZE_TYPE__ instead of unsigned long.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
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
fn pure_symbolic_range_boundary_decisions() {
    let extent = Count::Const(8);
    let signed_int_full = IndexFact::Range {
        lo: i128::from(i32::MIN),
        hi: Count::Const(i32::MAX as u128 + 1),
    };

    // Unguarded / non-linear symbolic index -> UnsupportedRange.
    assert_eq!(
        element_access(Some(&extent), &IndexFact::Unknown),
        Decision::Undecided(Refusal::UnsupportedRange)
    );

    // Upper-only guarded signed index (`i < 8`, `i` may be negative) -> RangeNotContained.
    let upper_only = narrow(Some(&signed_int_full), None, Some(Count::Const(8)));
    assert_eq!(
        element_access(Some(&extent), &upper_only),
        Decision::Undecided(Refusal::RangeNotContained)
    );

    // Lower-only guarded signed index (`i >= 0`, `i` may be >= 8) -> RangeNotContained.
    let lower_only = narrow(Some(&signed_int_full), Some(0), None);
    assert_eq!(
        element_access(Some(&extent), &lower_only),
        Decision::Undecided(Refusal::RangeNotContained)
    );

    // Off-by-one (`i >= 0 && i <= 8`, narrowed to `[0, 9)`) -> RangeNotContained.
    let off_by_one = narrow(Some(&lower_only), None, Some(Count::Const(9)));
    assert_eq!(
        element_access(Some(&extent), &off_by_one),
        Decision::Undecided(Refusal::RangeNotContained)
    );

    // Contradictory empty range (`i >= 8 && i < 4`) -> EmptyRange (no vacuous truth).
    let empty = IndexFact::Range {
        lo: 8,
        hi: Count::Const(4),
    };
    assert_eq!(
        element_access(Some(&extent), &empty),
        Decision::Undecided(Refusal::EmptyRange)
    );

    // Tightly bounded range (`i >= 0 && i < 8`) -> InBounds.
    let tight = narrow(Some(&lower_only), None, Some(Count::Const(8)));
    assert_eq!(element_access(Some(&extent), &tight), Decision::InBounds);
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls (never Safe)
// ---------------------------------------------------------------------------

#[test]
fn unguarded_symbolic_parameter_index_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(int i) { int a[8]; a[i] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-unsupported-range"), "{row:#?}");
}

#[test]
fn upper_only_guarded_signed_index_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(int i) { int a[8]; if (i < 8) { a[i] = 1; } }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-range-not-contained"), "{row:#?}");
}

#[test]
fn lower_only_guarded_signed_index_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(int i) { int a[8]; if (i >= 0) { a[i] = 1; } }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-range-not-contained"), "{row:#?}");
}

#[test]
fn off_by_one_guarded_range_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(int i) { int a[8]; if (i >= 0 && i <= 8) { a[i] = 1; } }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-range-not-contained"), "{row:#?}");
}

#[test]
fn nonlinear_arithmetic_index_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, unguarded_row) = analyze("void subject(int i, int j) { int a[8]; a[i * j] = 1; }");
    assert_eq!(
        row_verdict(&unguarded_row),
        BoundsVerdict::Unknown,
        "{unguarded_row:#?}"
    );
    assert_ne!(unguarded_row.verdict, "Safe");
    assert!(
        has_reason(&unguarded_row, "bounds-unsupported-range"),
        "{unguarded_row:#?}"
    );

    let (_, guarded_operands_row) = analyze(
        "void subject(int i, int j) { int a[8]; if (i >= 0 && i < 8 && j >= 0 && j < 8) { a[i * j] = 1; } }",
    );
    assert_eq!(
        row_verdict(&guarded_operands_row),
        BoundsVerdict::Unknown,
        "{guarded_operands_row:#?}"
    );
    assert_ne!(guarded_operands_row.verdict, "Safe");
    assert!(
        has_reason(&guarded_operands_row, "bounds-unsupported-range"),
        "{guarded_operands_row:#?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls (Safe with report recheck)
// ---------------------------------------------------------------------------

#[test]
fn canonical_bounded_loop_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) =
        analyze("void subject(void) { int a[8]; for (int i = 0; i < 8; i++) { a[i] = 1; } }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
}

#[test]
fn tightly_guarded_signed_index_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(int i) { int a[8]; if (i >= 0 && i < 8) { a[i] = 1; } }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
}

/// Every case above, replayed and pinned by
/// `locks/bounds_symbolic_ranges.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "bounds_symbolic_ranges",
        "subject",
        "bounds_symbolic_ranges",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "pure_symbolic_range_boundary_decisions",
                pure_symbolic_range_boundary_decisions as fn(),
            ),
            (
                "unguarded_symbolic_parameter_index_stays_unknown",
                unguarded_symbolic_parameter_index_stays_unknown as fn(),
            ),
            (
                "upper_only_guarded_signed_index_stays_unknown",
                upper_only_guarded_signed_index_stays_unknown as fn(),
            ),
            (
                "lower_only_guarded_signed_index_stays_unknown",
                lower_only_guarded_signed_index_stays_unknown as fn(),
            ),
            (
                "off_by_one_guarded_range_stays_unknown",
                off_by_one_guarded_range_stays_unknown as fn(),
            ),
            (
                "nonlinear_arithmetic_index_stays_unknown",
                nonlinear_arithmetic_index_stays_unknown as fn(),
            ),
            (
                "canonical_bounded_loop_certifies_safe",
                canonical_bounded_loop_certifies_safe as fn(),
            ),
            (
                "tightly_guarded_signed_index_certifies_safe",
                tightly_guarded_signed_index_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/bounds_symbolic_ranges.verdicts.lock"));
}
