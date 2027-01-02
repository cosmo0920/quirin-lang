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

//! Card CG24-FRAME-AND-SLOT-PRECISION (gateway rule 11e): conformance boundary
//! for bounds frame precision, loop call invalidation, and reallocated slots in
//! `analyze_bounds_c11` / `check_bounds_report`.
//!
//! Negative fail-closed controls (never `Safe`):
//! - (a) Calling an in-unit local helper without a declared bounds frame
//!   (`helper(p); p[0] = 1;`) never infers a frame summary and stays `Unknown`
//!   (both with and without a declared precondition on `subject`).
//! - (b) Writing through a pointer inside a loop containing an unmodeled call
//!   (`for (int i = 0; i < 4; i++) { touch(p); p[i] = 1; }`) does not preserve
//!   non-source extents across the call and stays `Unknown`.
//! - (c) Writing through a `realloc`-returned pointer
//!   (`int *q = (int *)my_realloc(p, 16); q[0] = 1;`) or a slot rewritten by
//!   `bounds_frame_moves` gets no inferred extent and stays `Unknown`.
//!
//! Positive controls (`Safe` with `check_bounds_report`):
//! - Direct fixed-size automatic array write
//!   (`int a[4]; for (int i = 0; i < 4; i++) { a[i] = 1; }`) certifies `Safe`
//!   with `check_bounds_report`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long`, no
//! `typedef enum`).

#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use qcore_c_gateway::index_extent::{
    BoundsFunctionRow, BoundsUnitReport, analyze_bounds_c11, check_bounds_report, row_verdict,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_core::index_extent::{
    BoundsVerdict, Count, Decision, Facts, IndexFact, PointerFact, Refusal, Standing, Unit,
    element_access,
};
use qcore_core::index_extent_frames::{CallFrame, FrameMode, FrameTouch, frame_at_call};

// LLP64-safe declarations: use __SIZE_TYPE__ instead of unsigned long.
const DECLARATIONS: &str = "\
typedef __SIZE_TYPE__ size_t;
void touch(int *p);
void *my_realloc(void *ptr, size_t n);
void grow_slot(int **slot, size_t n);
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

fn load_contracts(text: &str) -> BoundsContracts {
    load_bounds_contract_sources(&BTreeMap::from([(
        "cg24_frame_slot_precision.qv".to_owned(),
        format!("module contract;\n{text}"),
    )]))
    .expect("bounds fixture loads")
}

fn analyze_with_contracts(
    source: &str,
    contracts: &BoundsContracts,
) -> (BoundsUnitReport, BoundsFunctionRow) {
    let text = format!("{DECLARATIONS}\n{source}\n");
    let unit = C11TranslationUnit {
        source: &text,
        ..Default::default()
    };
    let functions = vec!["subject".to_owned()];
    let report = analyze_bounds_c11(&unit, &functions, contracts)
        .unwrap_or_else(|error| panic!("bounds consumer refused fixture: {error}\n{text}"));
    check_bounds_report(&report, &unit, &functions, contracts)
        .expect("bounds report rechecks cleanly");
    let row = report
        .row("subject")
        .unwrap_or_else(|| panic!("`subject` missing from bounds report: {report:#?}"))
        .clone();
    verdict_lock::record_running_case(
        &format!("// contracts: {contracts:?}\n{text}"),
        row.verdict,
        row.reasons.clone(),
    );
    (report, row)
}

fn analyze(source: &str) -> (BoundsUnitReport, BoundsFunctionRow) {
    analyze_with_contracts(source, &BoundsContracts::default())
}

fn has_reason(row: &BoundsFunctionRow, code: &str) -> bool {
    row.reasons.iter().any(|r| r.contains(code))
        || row.accesses.iter().any(|a| a.actual.contains(code))
}

const SUBJECT_EXTENT_4: &str = "\
extern fn subject(p: ptr<mut, u8>) -> unit
contract {
    requires bounds_contract_v1;
    requires bounds_extent(p, 4, elements);
};
";

// ---------------------------------------------------------------------------
// Pure core decision controls (no Clang required)
// ---------------------------------------------------------------------------

#[test]
fn pure_frame_loop_and_slot_invalidation_fail_closed() {
    // Absent or refuted declared frame resolves to CallFrame::Unstated.
    assert_eq!(frame_at_call(None, false, false), CallFrame::Unstated);
    assert_eq!(
        frame_at_call(
            Some(vec![FrameTouch {
                mode: FrameMode::Reads,
                addr: None,
            }]),
            true,
            false,
        ),
        CallFrame::Unstated
    );

    // Non-source pointer fact is withdrawn by Unstated and by Moves; source
    // fixed-array fact survives.
    let mut facts = Facts::default();
    facts.pointers.insert(
        "p".to_owned(),
        PointerFact {
            object: "p@entry".to_owned(),
            count: Count::Const(4),
            unit: Unit::Elements,
            offset: IndexFact::Const(0),
            standing: Standing::Resolved,
            source_object: false,
        },
    );
    facts.pointers.insert(
        "a".to_owned(),
        PointerFact {
            object: "local_a".to_owned(),
            count: Count::Const(4),
            unit: Unit::Elements,
            offset: IndexFact::Const(0),
            standing: Standing::Source,
            source_object: true,
        },
    );

    let mut after_unstated = facts.clone();
    after_unstated.call_frame(&CallFrame::Unstated);
    assert!(!after_unstated.pointers.contains_key("p"));
    assert!(after_unstated.pointers.contains_key("a"));

    let mut after_move_slot = facts;
    after_move_slot.call_frame(&CallFrame::Closed {
        touches: vec![FrameTouch {
            mode: FrameMode::Moves,
            addr: Some("p".to_owned()),
        }],
        held: false,
    });
    assert!(!after_move_slot.pointers.contains_key("p"));
    assert!(after_move_slot.pointers.contains_key("a"));

    // Missing extent never certifies InBounds; direct fixed array [0, 4) does.
    assert_eq!(
        element_access(None, &IndexFact::Const(0)),
        Decision::Undecided(Refusal::MissingExtent)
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
fn local_helper_without_declared_frame_never_infers_summary() {
    if !clang_available() {
        return;
    }
    let source = "\
static void helper(int *p) { (void)p; }
void subject(int *p) { helper(p); p[0] = 1; }
";
    // Without any contract: stays Unknown.
    let (_, row_plain) = analyze(source);
    assert_eq!(
        row_verdict(&row_plain),
        BoundsVerdict::Unknown,
        "{row_plain:#?}"
    );
    assert_ne!(row_plain.verdict, "Safe");
    assert!(
        has_reason(&row_plain, "bounds-missing-extent"),
        "{row_plain:#?}"
    );

    // Even when `subject` declares `bounds_extent(p, 4, elements)`, calling the
    // in-unit `helper(p)` without a declared bounds frame infers no summary and
    // drops `p`'s non-source extent: stays Unknown (never Safe).
    let contracts = load_contracts(SUBJECT_EXTENT_4);
    let (_, row_with_pre) = analyze_with_contracts(source, &contracts);
    assert_eq!(
        row_verdict(&row_with_pre),
        BoundsVerdict::Unknown,
        "{row_with_pre:#?}"
    );
    assert_ne!(row_with_pre.verdict, "Safe");
    assert!(
        has_reason(&row_with_pre, "bounds-missing-extent"),
        "{row_with_pre:#?}"
    );
}

#[test]
fn loop_with_unmodeled_call_does_not_preserve_non_source_extent() {
    if !clang_available() {
        return;
    }
    let source = "\
void subject(int *p) {
    for (int i = 0; i < 4; i++) {
        touch(p);
        p[i] = 1;
    }
}
";
    // Without a contract: stays Unknown.
    let (_, row_plain) = analyze(source);
    assert_eq!(
        row_verdict(&row_plain),
        BoundsVerdict::Unknown,
        "{row_plain:#?}"
    );
    assert_ne!(row_plain.verdict, "Safe");
    assert!(
        has_reason(&row_plain, "bounds-missing-extent"),
        "{row_plain:#?}"
    );

    // With declared `bounds_extent(p, 4, elements)`: loop entry and unmodeled
    // `touch(p)` withdraw the non-source extent, so `p[i] = 1` stays Unknown.
    let contracts = load_contracts(SUBJECT_EXTENT_4);
    let (_, row_with_pre) = analyze_with_contracts(source, &contracts);
    assert_eq!(
        row_verdict(&row_with_pre),
        BoundsVerdict::Unknown,
        "{row_with_pre:#?}"
    );
    assert_ne!(row_with_pre.verdict, "Safe");
    assert!(
        has_reason(&row_with_pre, "bounds-missing-extent"),
        "{row_with_pre:#?}"
    );
}

#[test]
fn reallocated_pointer_and_moving_slot_get_no_inferred_extent() {
    if !clang_available() {
        return;
    }
    // (c1) Uncontracted realloc-returned pointer: no extent inferred from `16`.
    let realloc_source = "\
void subject(int *p) {
    int *q = (int *)my_realloc(p, 16);
    q[0] = 1;
}
";
    let (_, realloc_row) = analyze(realloc_source);
    assert_eq!(
        row_verdict(&realloc_row),
        BoundsVerdict::Unknown,
        "{realloc_row:#?}"
    );
    assert_ne!(realloc_row.verdict, "Safe");
    assert!(
        has_reason(&realloc_row, "bounds-missing-extent"),
        "{realloc_row:#?}"
    );

    // (c2) In-place slot reallocation via `bounds_frame_moves`: old extent is
    // withdrawn and the reallocated slot receives no inferred extent.
    let slot_source = "\
void subject(int *p) {
    grow_slot(&p, 16);
    p[0] = 1;
}
";
    let slot_contracts = load_contracts(&format!(
        "{SUBJECT_EXTENT_4}
extern fn grow_slot(slot: ptr<mut, ptr<mut, u8>>, n: usize) -> unit
contract {{
    requires bounds_contract_v1;
    ensures normal bounds_frame_moves(slot);
}};
"
    ));
    let (_, slot_row) = analyze_with_contracts(slot_source, &slot_contracts);
    assert_eq!(
        row_verdict(&slot_row),
        BoundsVerdict::Unknown,
        "{slot_row:#?}"
    );
    assert_ne!(slot_row.verdict, "Safe");
    assert!(
        has_reason(&slot_row, "bounds-missing-extent"),
        "{slot_row:#?}"
    );
}

// ---------------------------------------------------------------------------
// Positive control (Safe with check_bounds_report)
// ---------------------------------------------------------------------------

#[test]
fn direct_fixed_size_automatic_array_loop_write_certifies_safe() {
    if !clang_available() {
        return;
    }
    let (_, row) =
        analyze("void subject(void) { int a[4]; for (int i = 0; i < 4; i++) { a[i] = 1; } }");
    assert_eq!(row_verdict(&row), BoundsVerdict::Safe, "{row:#?}");
    assert_eq!(row.verdict, "Safe");
}

/// Every case above, replayed and pinned by
/// `locks/bounds_frame_and_slot_precision.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "bounds_frame_and_slot_precision",
        "subject",
        "bounds_frame_and_slot_precision",
        &verdict_lock::canonical_contracts_sha256(&[]),
        &[
            (
                "pure_frame_loop_and_slot_invalidation_fail_closed",
                pure_frame_loop_and_slot_invalidation_fail_closed as fn(),
            ),
            (
                "local_helper_without_declared_frame_never_infers_summary",
                local_helper_without_declared_frame_never_infers_summary as fn(),
            ),
            (
                "loop_with_unmodeled_call_does_not_preserve_non_source_extent",
                loop_with_unmodeled_call_does_not_preserve_non_source_extent as fn(),
            ),
            (
                "reallocated_pointer_and_moving_slot_get_no_inferred_extent",
                reallocated_pointer_and_moving_slot_get_no_inferred_extent as fn(),
            ),
            (
                "direct_fixed_size_automatic_array_loop_write_certifies_safe",
                direct_fixed_size_automatic_array_loop_write_certifies_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/bounds_frame_and_slot_precision.verdicts.lock"
    ));
}
