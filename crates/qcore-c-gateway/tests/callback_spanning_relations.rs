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

//! Card CG24-CALLBACK-SPANNING-RELATIONS (gateway rule 11e): conformance
//! boundary for borrow and extent relations spanning a callback.
//!
//! Negative fail-closed controls (never `Safe`):
//! - In bounds analysis (`analyze_bounds_c11`):
//!   1. Passing a pointer derived from a local fixed array to an indirect
//!      callback (`int a[4]; int *p = a; cb(p); p[0] = 1;`) stays `Unknown`
//!      (`bounds-missing-extent`).
//!   2. Passing a pointer whose extent comes from an allocation (`make_buf(4)`)
//!      or a declared precondition (`bounds_extent(p, 4, elements)`) across an
//!      indirect callback (`cb(p)` or `cb()`) or an uncontracted call
//!      (`opaque_void()`) loses its non-source extent via `CallFrame::Unstated`
//!      and stays `Unknown` (`bounds-missing-extent`).
//!   3. Passing the address of a pointer local (`cb(&p)`) to an indirect
//!      callback leaves `p` untracked and stays `Unknown`.
//! - In custody analysis (`clang_gap::g`):
//!   1. Invoking an open callback `cb(p);` (unguarded or null-guarded) on a
//!      live `q_alloc()` pointer before `q_free(p);` stays `Unknown` (never
//!      `Safe`).
//!   2. Passing `&p` to an open callback `cb(&p);` before `q_free(p);` stays
//!      `Unknown` (never `Safe`).
//!
//! Positive controls (`Safe`):
//! - In bounds analysis (`analyze_bounds_c11` + `check_bounds_report`):
//!   1. An automatic fixed array `int a[4];` written after a pure scalar call
//!      (`int v = pure_scalar(1); a[0] = v;`) certifies `Safe`.
//!   2. A pointer to a source-established fixed array (`int a[4]; int *p = a;`)
//!      written after a pure scalar call certifies `Safe`.
//!   3. A non-source allocated or declared pointer passed to a contracted
//!      read-only callee (`bounds_frame_reads`) certifies `Safe`.
//! - In custody analysis (`clang_gap::g`):
//!   1. A clean contracted read-only borrow `r_borrow_code(p); q_free(p);`
//!      certifies `Safe`.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__`, no plain `long` at contract
//! positions, no `typedef enum`). Contracts are synthetic trusted test
//! assumptions, not library facts.

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use std::collections::BTreeMap;

use clang_gap::clang_available;
use qcore_c_gateway::index_extent::{
    BoundsFunctionRow, BoundsUnitReport, analyze_bounds_c11, check_bounds_report, row_verdict,
};
use qcore_c_gateway::legacy_c::C11TranslationUnit;
use qcore_contract::bounds_contract::{BoundsContracts, load_bounds_contract_sources};
use qcore_core::index_extent::{
    BoundsVerdict, Count, Facts, IndexFact, PointerFact, Standing, Unit,
};
use qcore_core::index_extent_frames::{CallFrame, FrameMode, FrameTouch};

/// Route G, reported to `verdict_lock_matches`'s replay (a no-op elsewhere).
fn g(source: &str) -> clang_gap::G {
    let run = clang_gap::g(source);
    verdict_lock::record_running_case(
        &format!("{}\n{source}\n", clang_gap::DECLARATIONS),
        &format!("{:?}", run.status),
        run.diagnostics.clone(),
    );
    run
}

// LLP64-safe declarations: use __SIZE_TYPE__ for size_t, never plain long.
const BOUNDS_DECLS: &str = "\
typedef __SIZE_TYPE__ size_t;
int *make_buf(size_t n);
void read_only(int *q);
void opaque_void(void);
void opaque_ptr(int *q);
int pure_scalar(int x);
";

const BOUNDS_CONTRACTS_SRC: &str = "\
extern fn make_buf(n: usize) -> ptr<mut, u8>
contract {
    requires bounds_contract_v1;
    ensures normal bounds_return_extent(n, elements);
};
extern fn read_only(q: ptr<mut, u8>) -> unit
contract {
    requires bounds_contract_v1;
    ensures normal bounds_frame_reads(q);
};
";

const SUBJECT_EXTENT_CONTRACT: &str = "\
extern fn subject(p: ptr<mut, u8>, cb: ptr<mut, u8>) -> unit
contract {
    requires bounds_contract_v1;
    requires bounds_extent(p, 4, elements);
};
";

fn load_contracts(text: &str) -> BoundsContracts {
    load_bounds_contract_sources(&BTreeMap::from([(
        "cg24_cb.qv".to_owned(),
        format!("module contract;\n{text}"),
    )]))
    .expect("bounds fixture contracts load")
}

fn analyze_bounds(
    source: &str,
    contracts: &BoundsContracts,
) -> (BoundsUnitReport, BoundsFunctionRow) {
    let text = format!("{BOUNDS_DECLS}\n{source}\n");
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
    (report, row)
}

fn has_reason(row: &BoundsFunctionRow, code: &str) -> bool {
    row.reasons.iter().any(|r| r.contains(code))
        || row.accesses.iter().any(|a| a.actual.contains(code))
}

// ---------------------------------------------------------------------------
// Pure core frame-withdrawal controls (no Clang required)
// ---------------------------------------------------------------------------

#[test]
fn pure_unstated_call_frame_withdraws_non_source_and_keeps_source_extent() {
    let mut facts = Facts::default();
    facts.pointers.insert(
        "heap_p".to_owned(),
        PointerFact {
            object: "alloc#1".to_owned(),
            count: Count::Const(4),
            unit: Unit::Elements,
            offset: IndexFact::Const(0),
            standing: Standing::Resolved,
            source_object: false,
        },
    );
    facts.pointers.insert(
        "local_a".to_owned(),
        PointerFact {
            object: "a".to_owned(),
            count: Count::Const(4),
            unit: Unit::Elements,
            offset: IndexFact::Const(0),
            standing: Standing::Source,
            source_object: true,
        },
    );

    // An unstated call (indirect callback or uncontracted callee) withdraws
    // every non-source extent while retaining source-established arrays.
    let held = facts.call_frame(&CallFrame::Unstated);
    assert!(held.is_empty());
    assert!(!facts.pointers.contains_key("heap_p"));
    assert!(facts.pointers.contains_key("local_a"));

    // A resolved closed read-only frame preserves non-source extents.
    let mut read_facts = Facts::default();
    read_facts.pointers.insert(
        "heap_p".to_owned(),
        PointerFact {
            object: "alloc#1".to_owned(),
            count: Count::Const(4),
            unit: Unit::Elements,
            offset: IndexFact::Const(0),
            standing: Standing::Resolved,
            source_object: false,
        },
    );
    let read_held = read_facts.call_frame(&CallFrame::Closed {
        touches: vec![FrameTouch {
            mode: FrameMode::Reads,
            addr: None,
        }],
        held: false,
    });
    assert!(read_held.is_empty());
    assert!(read_facts.pointers.contains_key("heap_p"));
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: bounds across indirect callback / uncontracted call
// ---------------------------------------------------------------------------

#[test]
fn bounds_local_array_pointer_across_indirect_callback_stays_unknown() {
    if !clang_available() {
        return;
    }
    let empty = BoundsContracts::default();
    let (_, row) = analyze_bounds(
        "void subject(void (*cb)(int *)) { int a[4]; int *p = a; cb(p); p[0] = 1; }",
        &empty,
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-missing-extent"), "{row:#?}");

    // Passing the address of the pointer local to an indirect callback also stays Unknown.
    let (_, slot_row) = analyze_bounds(
        "void subject(void (*cb)(int **)) { int a[4]; int *p = a; cb(&p); p[0] = 1; }",
        &empty,
    );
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

#[test]
fn bounds_allocated_pointer_loses_non_source_extent_across_callback_and_uncontracted_call() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(BOUNDS_CONTRACTS_SRC);

    // Indirect callback receiving the allocated pointer.
    let (_, cb_ptr_row) = analyze_bounds(
        "void subject(void (*cb)(int *)) { int *p = make_buf(4); cb(p); p[0] = 1; }",
        &contracts,
    );
    assert_eq!(
        row_verdict(&cb_ptr_row),
        BoundsVerdict::Unknown,
        "{cb_ptr_row:#?}"
    );
    assert_ne!(cb_ptr_row.verdict, "Safe");
    assert!(
        has_reason(&cb_ptr_row, "bounds-missing-extent"),
        "{cb_ptr_row:#?}"
    );

    // Even a 0-argument indirect callback withdraws the non-source extent via CallFrame::Unstated.
    let (_, cb_void_row) = analyze_bounds(
        "void subject(void (*cb)(void)) { int *p = make_buf(4); cb(); p[0] = 1; }",
        &contracts,
    );
    assert_eq!(
        row_verdict(&cb_void_row),
        BoundsVerdict::Unknown,
        "{cb_void_row:#?}"
    );
    assert_ne!(cb_void_row.verdict, "Safe");
    assert!(
        has_reason(&cb_void_row, "bounds-missing-extent"),
        "{cb_void_row:#?}"
    );

    // Uncontracted direct calls (with or without the pointer) also withdraw non-source extents.
    let (_, opaque_void_row) = analyze_bounds(
        "void subject(void) { int *p = make_buf(4); opaque_void(); p[0] = 1; }",
        &contracts,
    );
    assert_eq!(
        row_verdict(&opaque_void_row),
        BoundsVerdict::Unknown,
        "{opaque_void_row:#?}"
    );
    assert_ne!(opaque_void_row.verdict, "Safe");
    assert!(
        has_reason(&opaque_void_row, "bounds-missing-extent"),
        "{opaque_void_row:#?}"
    );

    let (_, opaque_ptr_row) = analyze_bounds(
        "void subject(void) { int *p = make_buf(4); opaque_ptr(p); p[0] = 1; }",
        &contracts,
    );
    assert_eq!(
        row_verdict(&opaque_ptr_row),
        BoundsVerdict::Unknown,
        "{opaque_ptr_row:#?}"
    );
    assert_ne!(opaque_ptr_row.verdict, "Safe");
    assert!(
        has_reason(&opaque_ptr_row, "bounds-missing-extent"),
        "{opaque_ptr_row:#?}"
    );
}

#[test]
fn bounds_declared_param_extent_lost_across_indirect_callback() {
    if !clang_available() {
        return;
    }
    let contracts = load_contracts(SUBJECT_EXTENT_CONTRACT);
    let (_, row) = analyze_bounds(
        "void subject(int *p, void (*cb)(int *)) { cb(p); p[0] = 1; }",
        &contracts,
    );
    assert_eq!(row_verdict(&row), BoundsVerdict::Unknown, "{row:#?}");
    assert_ne!(row.verdict, "Safe");
    assert!(has_reason(&row, "bounds-missing-extent"), "{row:#?}");
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: custody across an open callback
// ---------------------------------------------------------------------------

#[test]
fn custody_open_callback_on_live_allocation_stays_unknown() {
    if !clang_available() {
        return;
    }
    for (id, source) in [
        (
            "unguarded_open_callback",
            "void subject(void (*cb)(void *)) { void *p = q_alloc(); cb(p); q_free(p); }",
        ),
        (
            "null_guarded_open_callback",
            "void subject(void (*cb)(void *)) { void *p = q_alloc(); if (cb) { cb(p); } q_free(p); }",
        ),
        (
            "slot_open_callback",
            "void subject(void (*cb)(void **)) { void *p = q_alloc(); if (cb) { cb(&p); } q_free(p); }",
        ),
    ] {
        let run = g(source);
        assert!(
            !run.safe() && run.unknown(),
            "{id}: open callback on live allocation must stay fail-closed Unknown, got {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: automatic fixed array + contracted read-only borrow -> Safe
// ---------------------------------------------------------------------------

#[test]
fn positive_controls_fixed_array_after_pure_scalar_call_and_contracted_read_only_certify_safe() {
    if !clang_available() {
        return;
    }
    let empty = BoundsContracts::default();

    // Automatic fixed array written after a pure scalar call.
    let (_, array_row) = analyze_bounds(
        "void subject(void) { int a[4]; int v = pure_scalar(1); a[0] = v; }",
        &empty,
    );
    assert_eq!(
        row_verdict(&array_row),
        BoundsVerdict::Safe,
        "{array_row:#?}"
    );
    assert_eq!(array_row.verdict, "Safe");

    // Pointer to a source-established fixed array written after a pure scalar call.
    let (_, ptr_row) = analyze_bounds(
        "void subject(void) { int a[4]; int *p = a; (void)pure_scalar(1); p[0] = 1; }",
        &empty,
    );
    assert_eq!(row_verdict(&ptr_row), BoundsVerdict::Safe, "{ptr_row:#?}");
    assert_eq!(ptr_row.verdict, "Safe");

    // Allocated non-source pointer preserved across a contracted read-only callee.
    let contracts = load_contracts(BOUNDS_CONTRACTS_SRC);
    let (_, read_only_row) = analyze_bounds(
        "void subject(void) { int *p = make_buf(4); read_only(p); p[0] = 1; }",
        &contracts,
    );
    assert_eq!(
        row_verdict(&read_only_row),
        BoundsVerdict::Safe,
        "{read_only_row:#?}"
    );
    assert_eq!(read_only_row.verdict, "Safe");
}

#[test]
fn positive_control_custody_contracted_read_only_borrow_certifies_safe() {
    if !clang_available() {
        return;
    }
    let run = g("void subject(void) { void *p = q_alloc(); r_borrow_code(p); q_free(p); }");
    assert!(
        run.safe(),
        "clean contracted read-only borrow before q_free must certify Safe, got {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/callback_spanning_relations.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite("callback_spanning_relations","subject","callback_spanning_relations",&{
        let sources = clang_gap::contract_sources();
        let sources = sources
            .iter()
            .map(|(name, text)| (name.as_str(), text.as_str()))
            .collect::<Vec<_>>();
        verdict_lock::canonical_contracts_sha256(&sources)
    },&[("pure_unstated_call_frame_withdraws_non_source_and_keeps_source_extent", pure_unstated_call_frame_withdraws_non_source_and_keeps_source_extent as fn()),("bounds_local_array_pointer_across_indirect_callback_stays_unknown", bounds_local_array_pointer_across_indirect_callback_stays_unknown as fn()),("bounds_allocated_pointer_loses_non_source_extent_across_callback_and_uncontracted_call", bounds_allocated_pointer_loses_non_source_extent_across_callback_and_uncontracted_call as fn()),("bounds_declared_param_extent_lost_across_indirect_callback", bounds_declared_param_extent_lost_across_indirect_callback as fn()),("custody_open_callback_on_live_allocation_stays_unknown", custody_open_callback_on_live_allocation_stays_unknown as fn()),("positive_controls_fixed_array_after_pure_scalar_call_and_contracted_read_only_certify_safe", positive_controls_fixed_array_after_pure_scalar_call_and_contracted_read_only_certify_safe as fn()),("positive_control_custody_contracted_read_only_borrow_certifies_safe", positive_control_custody_contracted_read_only_borrow_certifies_safe as fn()),]);
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/callback_spanning_relations.verdicts.lock"
    ));
}
