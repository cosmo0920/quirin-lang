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

//! Card CG14-AGGREGATE-VALUE-POSITIONS (gateway rule 11f): record values and
//! compound literals outside a statement copy or a borrowed call actual stay
//! refused fail-closed (`Unknown`, never `Safe`), while custody-free statement
//! copies (`*dst = *src`, `dst->in = src->in`, `a = *src`) and borrowed
//! compound-literal actuals (`q_observe(&(struct Pair){ 1, 2 })`) certify
//! `Safe` with certificate recheck.
//!
//! All fixtures are LLP64-safe (`__SIZE_TYPE__` via `support/clang_gap.rs`,
//! no plain `long`, no `typedef enum`, one `subject` function per source).
//! Contracts are the CG00 fixture assumptions (`support/clang_gap.rs`).

#[path = "support/clang_gap.rs"]
mod clang_gap;
#[path = "support/verdict_lock.rs"]
mod verdict_lock;

use clang_gap::clang_available;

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

const PAIR_TYPES: &str = "\
struct Pair { int x; int y; };
struct Outer { struct Pair in; };
struct Pair make_pair(void);
void consume_pair(struct Pair p);
void uncontracted_observe(const struct Pair *p);
";

fn gp(source: &str) -> clang_gap::G {
    g(&format!("{PAIR_TYPES}{source}"))
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: record values outside statement copies (M08)
// ---------------------------------------------------------------------------

#[test]
fn returning_struct_by_value_stays_refused() {
    if !clang_available() {
        return;
    }
    let source = "struct Pair subject(struct Pair *p) { return *p; }";
    let run = gp(source);
    assert!(
        !run.safe(),
        "returning a struct by value must never certify Safe: {run:?}"
    );
    assert!(
        run.unknown(),
        "returning a struct by value must refuse fail-closed as Unknown: {run:?}"
    );
}

#[test]
fn passing_struct_by_value_to_callee_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Pair *p) { consume_pair(*p); }",
        "void subject(void) { struct Pair s = { 1, 2 }; consume_pair(s); }",
    ] {
        let run = gp(source);
        assert!(
            !run.safe(),
            "passing a struct by value must never certify Safe: {source}\n{run:?}"
        );
        assert!(
            run.unknown(),
            "passing a struct by value must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
    }
}

#[test]
fn copying_struct_from_call_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(struct Pair *dst) { *dst = make_pair(); }",
        "int subject(void) { struct Pair a = make_pair(); return a.x; }",
    ] {
        let run = gp(source);
        assert!(
            !run.safe(),
            "copying a struct from a call must never certify Safe: {source}\n{run:?}"
        );
        assert!(
            run.unknown(),
            "copying a struct from a call must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
    }
}

#[test]
fn copying_struct_from_conditional_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int c, struct Pair *dst, struct Pair *a, struct Pair *b) { *dst = c ? *a : *b; }",
        "int subject(int c, struct Pair *a, struct Pair *b) { struct Pair l = c ? *a : *b; return l.x; }",
    ] {
        let run = gp(source);
        assert!(
            !run.safe(),
            "copying a struct from a conditional must never certify Safe: {source}\n{run:?}"
        );
        assert!(
            run.unknown(),
            "copying a struct from a conditional must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Negative fail-closed controls: compound literals outside borrowed actuals (M10)
// ---------------------------------------------------------------------------

#[test]
fn returning_address_of_compound_literal_stays_refused() {
    if !clang_available() {
        return;
    }
    let source = "struct Pair *subject(void) { return &(struct Pair){ 1, 2 }; }";
    let run = gp(source);
    assert!(
        !run.safe(),
        "returning address of a compound literal must never certify Safe: {run:?}"
    );
    assert!(
        run.unknown(),
        "returning address of a compound literal must refuse fail-closed as Unknown: {run:?}"
    );
}

#[test]
fn compound_literal_passed_to_uncontracted_callee_stays_refused() {
    if !clang_available() {
        return;
    }
    let source = "void subject(void) { uncontracted_observe(&(struct Pair){ 1, 2 }); }";
    let run = gp(source);
    assert!(
        !run.safe(),
        "compound literal passed to uncontracted callee must never certify Safe: {run:?}"
    );
    assert!(
        run.unknown(),
        "compound literal passed to uncontracted callee must refuse fail-closed as Unknown: {run:?}"
    );
}

#[test]
fn compound_literal_assigned_to_pointer_stays_refused() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(void) { struct Pair *p = &(struct Pair){ 1, 2 }; q_observe(p); }",
        "void subject(void) { struct Pair *p = 0; p = &(struct Pair){ 1, 2 }; q_observe(p); }",
    ] {
        let run = gp(source);
        assert!(
            !run.safe(),
            "compound literal assigned to pointer must never certify Safe: {source}\n{run:?}"
        );
        assert!(
            run.unknown(),
            "compound literal assigned to pointer must refuse fail-closed as Unknown: {source}\n{run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: custody-free statement copies and borrowed compound literals
// ---------------------------------------------------------------------------

#[test]
fn custody_free_statement_copies_remain_safe() {
    if !clang_available() {
        return;
    }
    // `clang_gap::g` calls `check_legacy_safety_certificate` on every `Safe` result.
    for source in [
        "void subject(struct Pair *dst, struct Pair *src) { *dst = *src; }",
        "void subject(struct Outer *dst, struct Outer *src) { dst->in = src->in; }",
        "int subject(struct Pair *src) { struct Pair a = *src; return 0; }",
    ] {
        let run = gp(source);
        assert!(
            run.safe(),
            "custody-free statement copy must certify Safe with rechecked certificate: {source}\n{run:?}"
        );
    }
}

#[test]
fn borrowed_compound_literal_actual_remains_safe() {
    if !clang_available() {
        return;
    }
    // `clang_gap::g` calls `check_legacy_safety_certificate` on every `Safe` result.
    let source = "void subject(void) { q_observe(&(struct Pair){ 1, 2 }); }";
    let run = gp(source);
    assert!(
        run.safe(),
        "borrowed compound literal actual must certify Safe with rechecked certificate: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/aggregate_value_positions.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "aggregate_value_positions",
        "subject",
        "aggregate_value_positions",
        &{
            let sources = clang_gap::contract_sources();
            let sources = sources
                .iter()
                .map(|(name, text)| (name.as_str(), text.as_str()))
                .collect::<Vec<_>>();
            verdict_lock::canonical_contracts_sha256(&sources)
        },
        &[
            (
                "returning_struct_by_value_stays_refused",
                returning_struct_by_value_stays_refused as fn(),
            ),
            (
                "passing_struct_by_value_to_callee_stays_refused",
                passing_struct_by_value_to_callee_stays_refused as fn(),
            ),
            (
                "copying_struct_from_call_stays_refused",
                copying_struct_from_call_stays_refused as fn(),
            ),
            (
                "copying_struct_from_conditional_stays_refused",
                copying_struct_from_conditional_stays_refused as fn(),
            ),
            (
                "returning_address_of_compound_literal_stays_refused",
                returning_address_of_compound_literal_stays_refused as fn(),
            ),
            (
                "compound_literal_passed_to_uncontracted_callee_stays_refused",
                compound_literal_passed_to_uncontracted_callee_stays_refused as fn(),
            ),
            (
                "compound_literal_assigned_to_pointer_stays_refused",
                compound_literal_assigned_to_pointer_stays_refused as fn(),
            ),
            (
                "custody_free_statement_copies_remain_safe",
                custody_free_statement_copies_remain_safe as fn(),
            ),
            (
                "borrowed_compound_literal_actual_remains_safe",
                borrowed_compound_literal_actual_remains_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/aggregate_value_positions.verdicts.lock"
    ));
}
