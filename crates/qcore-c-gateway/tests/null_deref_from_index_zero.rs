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

//! Card NULL-DEREF-FROM-INDEX-ZERO-BOUNDS: conformance boundary for the
//! relation between index-zero bounds discharge (`p[0]` on a valid non-null
//! extent `len >= 1`) and non-nullability.
//!
//! Negative fail-closed controls (never `Safe`):
//! - Formal pointer with no established extent (`int *p; p[0] = 1;`) stays
//!   `Unknown` with `bounds-missing-extent` in `analyze_bounds_c11`.
//! - Dereferencing a null pointer (`int *p = 0; p[0] = 1;` and
//!   `((int *)0)[0] = 1;`) stays `Unknown` / non-`Safe` in `analyze_bounds_c11`.
//! - Dereferencing a one-past-the-end / zero-remaining-extent pointer
//!   (`int a[4]; int *p = a + 4; p[0] = 1;`) certifies `Unsafe` (never `Safe`).
//! - Pure core decisions: missing extent (`None`), zero extent (`Const(0)`),
//!   and symbolic extent (`Symbol("n")`) never discharge index `0` as
//!   `InBounds`.
//!
//! Positive controls (`Safe` with `check_bounds_report`):
//! - Automatic fixed array `int a[4]; a[0] = 1;` (established extent 4,
//!   index 0 in `[0, 4)`) certifies `Safe` in `analyze_bounds_c11` and rechecks
//!   cleanly with `check_bounds_report`.
//! - Minimum non-empty automatic fixed array `int a[1]; a[0] = 1;`
//!   (established extent 1, index 0 in `[0, 1)`) certifies `Safe` and rechecks
//!   cleanly with `check_bounds_report`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`, one `subject` function per `source` string).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use qcore_c_gateway::index_extent::{
    BoundsFunctionRow, BoundsUnitReport, analyze_bounds_c11, check_bounds_report, row_verdict,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_contract::bounds_contract::BoundsContracts;
use qcore_core::index_extent::{
    BoundsVerdict, Count, Decision, IndexFact, Refusal, element_access,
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

fn has_missing_extent(row: &BoundsFunctionRow) -> bool {
    row.reasons
        .iter()
        .any(|r| r.contains("bounds-missing-extent"))
        || row
            .accesses
            .iter()
            .any(|a| a.actual.contains("bounds-missing-extent"))
}

// ---------------------------------------------------------------------------
// Pure core decision controls (no Clang required)
// ---------------------------------------------------------------------------

#[test]
fn pure_index_zero_bounds_boundary() {
    // Missing extent: fail-closed Undecided(MissingExtent).
    assert_eq!(
        element_access(None, &IndexFact::Const(0)),
        Decision::Undecided(Refusal::MissingExtent)
    );
    // Zero-length / empty extent (including NULL's zero extent): OutOfBounds.
    assert_eq!(
        element_access(Some(&Count::Const(0)), &IndexFact::Const(0)),
        Decision::OutOfBounds
    );
    // Symbolic extent without proved lower bound >= 1: fail-closed Undecided.
    assert_eq!(
        element_access(Some(&Count::Symbol("n".to_owned())), &IndexFact::Const(0)),
        Decision::Undecided(Refusal::SymbolMismatch)
    );
    // Positive constant extents (len >= 1) discharge index 0 as InBounds.
    assert_eq!(
        element_access(Some(&Count::Const(1)), &IndexFact::Const(0)),
        Decision::InBounds
    );
    assert_eq!(
        element_access(Some(&Count::Const(4)), &IndexFact::Const(0)),
        Decision::InBounds
    );
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls (never Safe)
// ---------------------------------------------------------------------------

#[test]
fn formal_pointer_without_extent_index_zero_stays_unknown() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(int *p) { p[0] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_missing_extent(&row), "{row:#?}");
}

#[test]
fn null_pointer_index_zero_dereference_stays_non_safe() {
    if !clang_available() {
        return;
    }
    let (_, assigned_null) = analyze("void subject(void) { int *p = 0; p[0] = 1; }");
    assert_eq!(
        row_verdict(&assigned_null),
        BoundsVerdict::Unknown,
        "{assigned_null:#?}"
    );
    assert_ne!(assigned_null.verdict, "Safe");
    assert!(has_missing_extent(&assigned_null), "{assigned_null:#?}");

    let (_, cast_null) = analyze("void subject(void) { ((int *)0)[0] = 1; }");
    assert_eq!(
        row_verdict(&cast_null),
        BoundsVerdict::Unknown,
        "{cast_null:#?}"
    );
    assert_ne!(cast_null.verdict, "Safe");
    assert!(has_missing_extent(&cast_null), "{cast_null:#?}");
}

#[test]
fn one_past_the_end_zero_remaining_extent_never_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(void) { int a[4]; int *p = a + 4; p[0] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unsafe, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(
        row.accesses
            .iter()
            .any(|a| a.kind == "element-access" && a.actual == "violation"),
        "{row:#?}"
    );
}

// ---------------------------------------------------------------------------
// Positive controls (Safe with check_bounds_report)
// ---------------------------------------------------------------------------

#[test]
fn fixed_array_index_zero_certifies_safe_with_report_recheck() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(void) { int a[4]; a[0] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
    assert!(
        row.accesses
            .iter()
            .any(|a| a.kind == "element-access" && a.actual == "in-bounds"),
        "{row:#?}"
    );
}

#[test]
fn single_element_array_index_zero_certifies_safe_with_report_recheck() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(void) { int a[1]; a[0] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
    assert!(
        row.accesses
            .iter()
            .any(|a| a.kind == "element-access" && a.actual == "in-bounds"),
        "{row:#?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/null_deref_from_index_zero.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "null_deref_from_index_zero",
        "subject",
        "null_deref_from_index_zero",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "pure_index_zero_bounds_boundary",
                pure_index_zero_bounds_boundary as fn(),
            ),
            (
                "formal_pointer_without_extent_index_zero_stays_unknown",
                formal_pointer_without_extent_index_zero_stays_unknown as fn(),
            ),
            (
                "null_pointer_index_zero_dereference_stays_non_safe",
                null_pointer_index_zero_dereference_stays_non_safe as fn(),
            ),
            (
                "one_past_the_end_zero_remaining_extent_never_certifies_safe",
                one_past_the_end_zero_remaining_extent_never_certifies_safe as fn(),
            ),
            (
                "fixed_array_index_zero_certifies_safe_with_report_recheck",
                fixed_array_index_zero_certifies_safe_with_report_recheck as fn(),
            ),
            (
                "single_element_array_index_zero_certifies_safe_with_report_recheck",
                single_element_array_index_zero_certifies_safe_with_report_recheck as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/null_deref_from_index_zero.verdicts.lock"
    ));
}
