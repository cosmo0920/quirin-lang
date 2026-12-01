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

//! Card FORGET-MARK-BORROWED-USE (gateway rule 43 (4), amended; a module of
//! `cross_unit_elements_released.rs`, adding no test target): a use of an
//! object rule 43's forget withdrew at the imported `drain`'s
//! `ElementsReleased` clause.
//!
//! At base `1e7b9a0f1` (this probe) a `Borrowed` actual denoting the
//! withdrawn object is accepted: `BOTH_ARMS_USE_AFTER`, `STRAIGHT_USE_AFTER`,
//! `ALIAS_USE`, `ONE_ARM_USE`, `ONE_ARM_DRAIN` and `LOOP_CARRIED_USE` are
//! `Safe`. A member access, an address, a consumption, a release, a return
//! and a re-publication of it already refuse or are accused (each requires a
//! live, unmarked identity).
//!
//! Now a `Borrowed` actual whose binding may denote a forget-marked identity
//! refuses with the `forget-marked-use` reason, naming the clause's callee
//! and line, at the use's line: the six shapes are `Unknown`, and
//! `MEMBER_ACTUAL` and `REPUBLISHED` gain the reason beside their
//! `UnknownAlias`. Nothing is accused, and a fresh acquisition (rebound, or a
//! loop generation) stays `Safe`.
//!
//! The rows are the caller's status, its leak count and its other leaves.
//! Every `Unsafe` is provisional, over the synthetic trusted fixture
//! contracts; no row here claims that the drain released anything.

use super::*;

/// Each shape: its name and its program. `x` is acquired on the body's first
/// line, `body_line(0)` of the prepared unit.
const SHAPES: &[(&str, &str)] = &[
    // The registered instance: published on both arms (the must set holds
    // it), used through a `Borrowed` actual after the drain.
    (
        "BOTH_ARMS_USE_AFTER",
        "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
         if (flag) { mk_list_add(&x->_head, &q->items); }
         else { flag = flag + 1; flag = flag + 2; flag = flag + 3; mk_list_add(&x->_head, &q->items); }
         drain(q); q_use(x); }",
    ),
    // One path: publish, drain, use.
    (
        "STRAIGHT_USE_AFTER",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q); q_use(x); }",
    ),
    // A member read through the withdrawn object.
    (
        "MEMBER_READ",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q); q->total = x->close; }",
    ),
    // A member store through the withdrawn object.
    (
        "MEMBER_STORE",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q); x->close = 1; }",
    ),
    // A member of the withdrawn object handed to a `Borrowed` position.
    (
        "MEMBER_ACTUAL",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q); q_use(x->payload); }",
    ),
    // The address of the withdrawn object's link member, borrowed.
    (
        "ADDRESS_ACTUAL",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q); q_use(&x->_head); }",
    ),
    // The withdrawn object handed to a `Consumed` position.
    (
        "CONSUMED_ACTUAL",
        "void q_transfer(void *); void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q); q_transfer(x); }",
    ),
    // The withdrawn object handed to a `Released` position.
    (
        "RELEASED_ACTUAL",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q); q_free(x); }",
    ),
    // A copy of the withdrawn object's binding, borrowed.
    (
        "ALIAS_USE",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         struct item *y = x; mk_list_add(&x->_head, &q->items); drain(q); q_use(y); }",
    ),
    // The withdrawn object returned.
    (
        "RETURNED",
        "struct item *subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return 0;
         mk_list_add(&x->_head, &q->items); drain(q); return x; }",
    ),
    // The name rebound to a fresh acquisition after the drain.
    (
        "REACQUIRED",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q);
         x = q_alloc(); if (!x) return; q_use(x); q_free(x); }",
    ),
    // Each iteration acquires a fresh generation, uses it, then publishes
    // and drains it: the use reads the fresh generation only.
    (
        "LOOP_FRESH_GENERATION",
        "void subject(struct queue *q, int flag) {
         while (flag) { struct item *x = q_alloc(); if (!x) return; q_use(x);
         mk_list_add(&x->_head, &q->items); drain(q); flag = flag - 1; } }",
    ),
    // The withdrawn object published again, then used.
    (
        "REPUBLISHED",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q);
         mk_list_add(&x->_head, &q->items); q_use(x); }",
    ),
    // The use on one arm after the drain.
    (
        "ONE_ARM_USE",
        "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); drain(q); if (flag) { q_use(x); } }",
    ),
    // The drain on one arm, the use after the join.
    (
        "ONE_ARM_DRAIN",
        "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); if (flag) { drain(q); } q_use(x); }",
    ),
    // A use before the drain in a loop: the back edge carries the mark.
    (
        "LOOP_CARRIED_USE",
        "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items);
         while (flag) { q_use(x); drain(q); flag = flag - 1; } }",
    ),
    // Near miss: the use before the drain.
    (
        "USE_BEFORE",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         mk_list_add(&x->_head, &q->items); q_use(x); drain(q); }",
    ),
    // Near miss: an object never published.
    (
        "NEVER_PUBLISHED",
        "void subject(struct queue *q) { struct item *x = q_alloc(); if (!x) return;
         drain(q); q_use(x); q_free(x); }",
    ),
];

/// A caller's row: its status, its leak count and its other leaves (each
/// `Unsupported` description, or the debug form of any other kind), sorted.
type Row = (AnalysisStatus, usize, Vec<String>);

fn analysed(body: &str) -> Row {
    let exports = exports();
    let drain = &exports["drain"];
    let (status, diagnostics) = row(caller(body, drain, drain.contract.clone()));
    let leaks = diagnostics
        .iter()
        .filter(|kind| matches!(kind, LegacyDiagnosticKind::Leak { .. }))
        .count();
    let mut leaves = diagnostics
        .iter()
        .filter_map(|kind| match kind {
            LegacyDiagnosticKind::Leak { .. } => None,
            LegacyDiagnosticKind::Unsupported { description } => Some(description.clone()),
            other => Some(format!("{other:?}")),
        })
        .collect::<Vec<_>>();
    leaves.sort();
    (status, leaks, leaves)
}

/// The refusal of the borrowed actual `place` after the drain at `line`
/// (`body_line(k)` for the drain on the body's `k`-th line).
fn refused(place: &str, line: usize) -> String {
    format!(
        "borrowed actual `{place}` of `q_use` may denote an object the ElementsReleased clause \
         of `drain` at line {line} released (forget-marked-use)"
    )
}

/// The pinned rows, by shape. The base row is in the comment where it
/// differs.
fn expected(shape: &str) -> (AnalysisStatus, usize, Vec<String>) {
    use AnalysisStatus::{Safe, Unknown, Unsafe};
    let alias = |name: &str| format!("UnknownAlias {{ variable: \"{name}\" }}");
    let (status, leaks, leaves): (AnalysisStatus, usize, Vec<String>) = match shape {
        // Base: Safe.
        "BOTH_ARMS_USE_AFTER" => (Unknown, 0, vec![refused("x", body_line(3))]),
        // Base: Safe.
        "STRAIGHT_USE_AFTER" => (Unknown, 0, vec![refused("x", body_line(1))]),
        "MEMBER_READ" => (Unknown, 0, vec![alias("x")]),
        "MEMBER_STORE" => (Unknown, 0, vec![alias("x")]),
        // Base: the `UnknownAlias` alone.
        "MEMBER_ACTUAL" => (
            Unknown,
            0,
            vec![alias("x"), refused("x->payload", body_line(1))],
        ),
        "ADDRESS_ACTUAL" => (Unknown, 0, vec![alias("x")]),
        "CONSUMED_ACTUAL" => (Unsafe, 0, vec![custody_conflict()]),
        "RELEASED_ACTUAL" => (Unsafe, 0, vec![release_after_escape()]),
        // Base: Safe.
        "ALIAS_USE" => (Unknown, 0, vec![refused("y", body_line(1))]),
        "RETURNED" => (Unsafe, 0, vec![custody_conflict()]),
        "REACQUIRED" => (Safe, 0, vec![]),
        "LOOP_FRESH_GENERATION" => (Safe, 0, vec![]),
        // Base: the `UnknownAlias` alone.
        "REPUBLISHED" => (Unknown, 0, vec![alias("x"), refused("x", body_line(1))]),
        // Base: Safe.
        "ONE_ARM_USE" => (Unknown, 0, vec![refused("x", body_line(1))]),
        // Base: Safe.
        "ONE_ARM_DRAIN" => (Unknown, 0, vec![refused("x", body_line(1))]),
        // Base: Safe.
        "LOOP_CARRIED_USE" => (Unknown, 0, vec![refused("x", body_line(2))]),
        "USE_BEFORE" => (Safe, 0, vec![]),
        "NEVER_PUBLISHED" => (Safe, 0, vec![]),
        other => panic!("no pin for {other}"),
    };
    (status, leaks, leaves)
}

/// `x`'s acquisition, on the body's first line.
fn release_after_escape() -> String {
    format!(
        "ReleaseAfterEscape {{ acquisition_line: {} }}",
        body_line(0)
    )
}

fn custody_conflict() -> String {
    format!("CustodyConflict {{ acquisition_line: {} }}", body_line(0))
}

/// In probe mode, a line naming the program the next census lines belong to.
fn census_marker(shape: &str) {
    use std::io::Write as _;
    for variable in ["QCORE_MARK_CENSUS", "QCORE_FORGET_USE_CENSUS"] {
        let Some(path) = std::env::var_os(variable) else {
            continue;
        };
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(path)
            .expect("census stream");
        writeln!(file, "{{\"probe\":\"{shape}\"}}").expect("census marker");
    }
}

/// Every shape against its pin. With `QCORE_FORGET_USE_PROBE` set, the rows
/// are printed instead.
#[test]
fn forget_marked_use_rows() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    let print = std::env::var_os("QCORE_FORGET_USE_PROBE").is_some();
    let mut mismatches = Vec::new();
    for (shape, body) in SHAPES {
        if print {
            census_marker(shape);
        }
        let got = analysed(body);
        if print {
            eprintln!("PROBE {shape}: {got:?}");
        }
        let want = expected(shape);
        if got != want {
            mismatches.push(format!("{shape}: got {got:?}, want {want:?}"));
        }
    }
    if !print {
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }
}
