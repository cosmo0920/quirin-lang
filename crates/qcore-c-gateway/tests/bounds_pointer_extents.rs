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

//! Card CG16-BOUNDS-POINTER-EXTENTS (gateway rule 11s): conformance boundary
//! for bounds obligations on pointers with no established extent
//! (`index_extent.rs`, `analyze_bounds_c11`, `check_bounds_report`).
//!
//! Negative fail-closed controls (never `Safe`):
//! - Writing through a formal pointer parameter with no extent contract
//!   (`p[0] = 1;`) stays `Unknown` with `bounds-missing-extent`.
//! - Writing through a struct pointer member (`s->buf[0] = 1;` and
//!   `s.buf[0] = 1;`) stays `Unknown` with `bounds-missing-extent`.
//! - Writing through a pointer returned by a call with no extent contract
//!   (`int *p = get_ptr(); p[0] = 1;` and `get_ptr()[0] = 1;`) stays `Unknown`
//!   with `bounds-missing-extent`.
//! - Passing a pointer across an unmodeled step / uncontracted call
//!   (`uncontracted_step(a);`) stays `Unknown` with `bounds-missing-extent`.
//! - Out-of-bounds write into a fixed-size automatic array
//!   (`int a[4]; a[4] = 1;`) certifies `Unsafe` (never `Safe`).
//!
//! Positive controls (`Safe` with report recheck):
//! - Writing into a fixed-size automatic array with a proved constant in-bounds
//!   index (`int a[4]; a[2] = 1;`) certifies `Safe`.
//! - Writing into a fixed-size automatic array with a proved loop-bounded
//!   in-bounds index (`int a[4]; for (int i = 0; i < 4; i++) a[i] = 0;`)
//!   certifies `Safe`.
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
struct Holder { int *buf; size_t len; };
int *get_ptr(void);
void uncontracted_step(int *p);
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
fn pure_missing_extent_never_certifies_in_bounds() {
    assert_eq!(
        element_access(None, &IndexFact::Const(0)),
        Decision::Undecided(Refusal::MissingExtent)
    );
    assert_eq!(
        formation(None, &IndexFact::Const(0)),
        Decision::Undecided(Refusal::MissingExtent)
    );
    assert_eq!(
        element_access(Some(&Count::Const(4)), &IndexFact::Const(4)),
        Decision::OutOfBounds
    );
    assert_eq!(
        element_access(Some(&Count::Const(4)), &IndexFact::Const(2)),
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
fn formal_pointer_parameter_write_stays_unknown_missing_extent() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(int *p) { p[0] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_missing_extent(&row), "{row:#?}");
}

#[test]
fn struct_pointer_member_write_stays_unknown_missing_extent() {
    if !clang_available() {
        return;
    }
    let (_, arrow_row) = analyze("void subject(struct Holder *s) { s->buf[0] = 1; }");
    assert_eq!(
        row_verdict(&arrow_row),
        BoundsVerdict::Unknown,
        "{arrow_row:#?}"
    );
    assert_ne!(arrow_row.verdict, "Safe");
    assert!(has_missing_extent(&arrow_row), "{arrow_row:#?}");

    let (_, dot_row) = analyze("void subject(struct Holder s) { s.buf[0] = 1; }");
    assert_eq!(
        row_verdict(&dot_row),
        BoundsVerdict::Unknown,
        "{dot_row:#?}"
    );
    assert_ne!(dot_row.verdict, "Safe");
    assert!(has_missing_extent(&dot_row), "{dot_row:#?}");
}

#[test]
fn uncontracted_call_returned_pointer_write_stays_unknown_missing_extent() {
    if !clang_available() {
        return;
    }
    let (_, assigned_row) = analyze("void subject(void) { int *p = get_ptr(); p[0] = 1; }");
    assert_eq!(
        row_verdict(&assigned_row),
        BoundsVerdict::Unknown,
        "{assigned_row:#?}"
    );
    assert_ne!(assigned_row.verdict, "Safe");
    assert!(has_missing_extent(&assigned_row), "{assigned_row:#?}");

    let (_, direct_row) = analyze("void subject(void) { get_ptr()[0] = 1; }");
    assert_eq!(
        row_verdict(&direct_row),
        BoundsVerdict::Unknown,
        "{direct_row:#?}"
    );
    assert_ne!(direct_row.verdict, "Safe");
    assert!(has_missing_extent(&direct_row), "{direct_row:#?}");
}

#[test]
fn pointer_passed_across_unmodeled_call_stays_unknown_missing_extent() {
    if !clang_available() {
        return;
    }
    let (_, row) =
        analyze("void subject(void) { int a[4]; a[0] = 0; uncontracted_step(a); a[1] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_missing_extent(&row), "{row:#?}");
}

#[test]
fn fixed_array_out_of_bounds_write_never_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(void) { int a[4]; a[4] = 1; }");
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
// Positive controls (Safe with report recheck)
// ---------------------------------------------------------------------------

#[test]
fn fixed_array_proved_constant_write_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) = analyze("void subject(void) { int a[4]; a[2] = 1; }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
}

#[test]
fn fixed_array_proved_loop_bounded_write_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) =
        analyze("void subject(void) { int a[4]; for (int i = 0; i < 4; i++) { a[i] = 0; } }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
}

/// Every case above, replayed and pinned by
/// `locks/bounds_pointer_extents.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "bounds_pointer_extents",
        "subject",
        "bounds_pointer_extents",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "pure_missing_extent_never_certifies_in_bounds",
                pure_missing_extent_never_certifies_in_bounds as fn(),
            ),
            (
                "formal_pointer_parameter_write_stays_unknown_missing_extent",
                formal_pointer_parameter_write_stays_unknown_missing_extent as fn(),
            ),
            (
                "struct_pointer_member_write_stays_unknown_missing_extent",
                struct_pointer_member_write_stays_unknown_missing_extent as fn(),
            ),
            (
                "uncontracted_call_returned_pointer_write_stays_unknown_missing_extent",
                uncontracted_call_returned_pointer_write_stays_unknown_missing_extent as fn(),
            ),
            (
                "pointer_passed_across_unmodeled_call_stays_unknown_missing_extent",
                pointer_passed_across_unmodeled_call_stays_unknown_missing_extent as fn(),
            ),
            (
                "fixed_array_out_of_bounds_write_never_certifies_safe",
                fixed_array_out_of_bounds_write_never_certifies_safe as fn(),
            ),
            (
                "fixed_array_proved_constant_write_certifies_safe",
                fixed_array_proved_constant_write_certifies_safe as fn(),
            ),
            (
                "fixed_array_proved_loop_bounded_write_certifies_safe",
                fixed_array_proved_loop_bounded_write_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!("locks/bounds_pointer_extents.verdicts.lock"));
}
