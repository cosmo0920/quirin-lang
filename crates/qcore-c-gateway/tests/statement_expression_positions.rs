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

//! Card **CG07-STATEMENT-EXPRESSION-POSITIONS** (gateway rule 11g):
//! conformance suite verifying that GNU statement expressions `({ ... })` are
//! lowered ONLY in the four admitted positions (discarded expression statement,
//! whole single-declarator initializer, whole assignment to a plain named
//! object, whole `return` operand) and stay strictly refused fail-closed
//! (`Unknown`, never `Safe`) in all non-admitted positions.
//!
//! LLP64-safe: uses `clang_gap::DECLARATIONS` (`typedef __SIZE_TYPE__ size_t;`),
//! no plain `long`, no `typedef enum`, and one function per `source` string.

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

// ---------------------------------------------------------------------------
// Negative fail-closed controls: non-admitted positions -> Unknown (never Safe)
// ---------------------------------------------------------------------------

/// `({ ... })` inside a `?:` conditional arm stays refused fail-closed.
#[test]
fn statement_expression_in_ternary_arm_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(int cond, int a) { int x = cond ? ({ int t = a; t; }) : 0; return x; }",
        "int subject(int cond, int a) { return cond ? ({ int t = a; t; }) : 0; }",
    ] {
        let run = g(source);
        assert!(
            run.unknown(),
            "expected Unknown for ternary arm: {source}: {run:?}"
        );
        assert!(
            !run.safe(),
            "ternary arm must never be Safe: {source}: {run:?}"
        );
    }
}

/// `({ ... })` as a function call actual stays refused fail-closed.
#[test]
fn statement_expression_as_call_actual_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "void subject(int a) { cg_sink(({ int t = a; t; })); }",
        "int subject(void *p) { int x = r_borrow_code(({ void *q = p; q; })); return x; }",
    ] {
        let run = g(source);
        assert!(
            run.unknown(),
            "expected Unknown for call actual: {source}: {run:?}"
        );
        assert!(
            !run.safe(),
            "call actual must never be Safe: {source}: {run:?}"
        );
    }
}

/// `({ ... })` assigned to a struct member (`s->x = ({ ... })`) stays refused
/// fail-closed.
#[test]
fn statement_expression_assigned_to_struct_member_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    let source =
        "struct Box { int x; }; void subject(struct Box *s, int a) { s->x = ({ int t = a; t; }); }";
    let run = g(source);
    assert!(
        run.unknown(),
        "expected Unknown for member assignment: {source}: {run:?}"
    );
    assert!(
        !run.safe(),
        "member assignment must never be Safe: {source}: {run:?}"
    );
}

/// `({ ... })` under a cast (`(int)({ ... })`) stays refused fail-closed.
#[test]
fn statement_expression_under_cast_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(int a) { int x = (int)({ int t = a; t; }); return x; }",
        "int subject(int a) { return (int)({ int t = a; t; }); }",
    ] {
        let run = g(source);
        assert!(
            run.unknown(),
            "expected Unknown for cast operand: {source}: {run:?}"
        );
        assert!(
            !run.safe(),
            "cast operand must never be Safe: {source}: {run:?}"
        );
    }
}

/// `({ ... })` inside a binary arithmetic expression (`1 + ({ ... })`) stays
/// refused fail-closed.
#[test]
fn statement_expression_in_binary_operand_refuses_fail_closed() {
    if !clang_available() {
        return;
    }
    for source in [
        "int subject(int a) { int x = 1 + ({ int t = a; t; }); return x; }",
        "int subject(int a) { return 1 + ({ int t = a; t; }); }",
    ] {
        let run = g(source);
        assert!(
            run.unknown(),
            "expected Unknown for binary operand: {source}: {run:?}"
        );
        assert!(
            !run.safe(),
            "binary operand must never be Safe: {source}: {run:?}"
        );
    }
}

// ---------------------------------------------------------------------------
// Positive controls: the 4 admitted positions -> Safe with certificate recheck
// (`clang_gap::g` invokes `check_legacy_safety_certificate` on every Safe)
// ---------------------------------------------------------------------------

/// Admitted position 1: discarded expression statement.
#[test]
fn statement_expression_discarded_position_admitted_safe() {
    if !clang_available() {
        return;
    }
    let source = "void subject(void *p) { ({ q_observe(p); }); }";
    let run = g(source);
    assert!(
        run.safe(),
        "expected Safe for discarded position: {source}: {run:?}"
    );
}

/// Admitted position 2: whole single-declarator initializer.
#[test]
fn statement_expression_whole_single_decl_init_admitted_safe() {
    if !clang_available() {
        return;
    }
    let source =
        "int subject(void *p) { int x = ({ int t = r_borrow_code(p); t + 1; }); return x; }";
    let run = g(source);
    assert!(
        run.safe(),
        "expected Safe for whole single-declarator init: {source}: {run:?}"
    );
}

/// Admitted position 3: whole assignment to a plain named object.
#[test]
fn statement_expression_whole_named_assign_admitted_safe() {
    if !clang_available() {
        return;
    }
    let source =
        "int subject(void *p) { int x; x = ({ int t = r_borrow_code(p); t; }); return x; }";
    let run = g(source);
    assert!(
        run.safe(),
        "expected Safe for whole named assignment: {source}: {run:?}"
    );
}

/// Admitted position 4: whole `return` operand.
#[test]
fn statement_expression_whole_return_admitted_safe() {
    if !clang_available() {
        return;
    }
    let source = "int subject(void *p) { return ({ int t = r_borrow_code(p); t; }); }";
    let run = g(source);
    assert!(
        run.safe(),
        "expected Safe for whole return operand: {source}: {run:?}"
    );
}

/// Every case above, replayed and pinned by
/// `locks/statement_expression_positions.verdicts.lock`. The inline assertions stay as written.
#[test]
fn verdict_lock_matches() {
    if !verdict_lock::require_clang_if_emitting(qcore_c_gateway::clang_command().is_ok()) {
        return;
    }
    let session = verdict_lock::replay_suite(
        "statement_expression_positions",
        "subject",
        "statement_expression_positions",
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
                "statement_expression_in_ternary_arm_refuses_fail_closed",
                statement_expression_in_ternary_arm_refuses_fail_closed as fn(),
            ),
            (
                "statement_expression_as_call_actual_refuses_fail_closed",
                statement_expression_as_call_actual_refuses_fail_closed as fn(),
            ),
            (
                "statement_expression_assigned_to_struct_member_refuses_fail_closed",
                statement_expression_assigned_to_struct_member_refuses_fail_closed as fn(),
            ),
            (
                "statement_expression_under_cast_refuses_fail_closed",
                statement_expression_under_cast_refuses_fail_closed as fn(),
            ),
            (
                "statement_expression_in_binary_operand_refuses_fail_closed",
                statement_expression_in_binary_operand_refuses_fail_closed as fn(),
            ),
            (
                "statement_expression_discarded_position_admitted_safe",
                statement_expression_discarded_position_admitted_safe as fn(),
            ),
            (
                "statement_expression_whole_single_decl_init_admitted_safe",
                statement_expression_whole_single_decl_init_admitted_safe as fn(),
            ),
            (
                "statement_expression_whole_named_assign_admitted_safe",
                statement_expression_whole_named_assign_admitted_safe as fn(),
            ),
            (
                "statement_expression_whole_return_admitted_safe",
                statement_expression_whole_return_admitted_safe as fn(),
            ),
        ],
    );
    assert!(session.len() > 0, "the replay recorded no case");
    session.verify_or_emit(include_str!(
        "locks/statement_expression_positions.verdicts.lock"
    ));
}
