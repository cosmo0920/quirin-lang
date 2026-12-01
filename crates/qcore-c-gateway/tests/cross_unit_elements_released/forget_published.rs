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

//! Card FORGET-PUBLISHED-STALE-MARK (gateway rule 43, amended; a module of
//! `cross_unit_elements_released.rs`, adding no test target): rule 43's
//! `forget_published` at an imported `ElementsReleased` clause after a join
//! of paths that published differently.
//!
//! Each shape comes in two programs of the same shape whose arms reach the
//! join in opposite orders (the padding statements decide which arm the work
//! list finishes first). The rows are the caller's status, its leak count and
//! its leaves; the settled marks at each exit are the `QCORE_MARK_CENSUS`
//! lines of these fixtures (the card's report).
//!
//! At base `431700364` (probe `49318de43`) `JOINED` and `USE_AFTER` read the
//! order: the published arm first left a stale mark at the settled exit (rule
//! 11c's `EXIT_WITHHELD`), the unpublished arm first none; `LOOP_ONE_PATH`
//! and `LOOP_CARRIED` marked nothing in either order (the must-published set
//! had lost the publication at the join). Now the forget marks every
//! may-published identity, so each shape has one row: `JOINED`, `USE_AFTER`
//! and `LOOP_ONE_PATH` carry the mark and `EXIT_WITHHELD` in both orders, and
//! rule 84's replay cut keeps the open arm's leak witnessed (without the cut
//! they were `Unknown` with the `mark-without-refusal` reason in both
//! orders). `LOOP_CARRIED`'s marked generation is `ESCAPED` (never live), so
//! it stays `Safe`. The other shapes read no order and do not move.
//!
//! Every `Unsafe` is provisional, over the synthetic trusted fixture
//! contracts.

use super::*;

/// One shape: its name and its two orders.
type Shape = (&'static str, [(&'static str, &'static str); 2]);

const SHAPES: &[Shape] = &[
    // The registered instance: one-arm publication, the drain after the join.
    (
        "JOINED",
        [
            (
                "unpublished arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { flag = flag + 1; flag = flag + 2; mk_list_add(&x->_head, &q->items); }
                 drain(q); }",
            ),
            (
                "published arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { mk_list_add(&x->_head, &q->items); }
                 else { flag = flag + 1; flag = flag + 2; flag = flag + 3; } drain(q); }",
            ),
        ],
    ),
    // Sibling: the publication on both arms.
    (
        "BOTH_ARMS",
        [
            (
                "then arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { mk_list_add(&x->_head, &q->items); }
                 else { flag = flag + 1; flag = flag + 2; flag = flag + 3; mk_list_add(&x->_head, &q->items); }
                 drain(q); }",
            ),
            (
                "else arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { flag = flag + 1; flag = flag + 2; flag = flag + 3; mk_list_add(&x->_head, &q->items); }
                 else { mk_list_add(&x->_head, &q->items); }
                 drain(q); }",
            ),
        ],
    ),
    // Sibling: the drain before the join, on the publishing arm.
    (
        "DRAIN_BEFORE_JOIN",
        [
            (
                "open arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { flag = flag + 1; flag = flag + 2; mk_list_add(&x->_head, &q->items); drain(q); } }",
            ),
            (
                "drained arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { mk_list_add(&x->_head, &q->items); drain(q); }
                 else { flag = flag + 1; flag = flag + 2; flag = flag + 3; flag = flag + 4; } }",
            ),
        ],
    ),
    // Sibling: a loop-carried publication (each iteration publishes a fresh
    // generation; the loop head joins the entry with the back edge).
    (
        "LOOP_CARRIED",
        [
            (
                "publication last",
                "void subject(struct queue *q, int flag) {
                 while (flag) { struct item *x = q_alloc(); if (!x) return; flag = flag - 1;
                 mk_list_add(&x->_head, &q->items); }
                 drain(q); }",
            ),
            (
                "publication first",
                "void subject(struct queue *q, int flag) {
                 while (flag) { struct item *x = q_alloc(); if (!x) return;
                 mk_list_add(&x->_head, &q->items); flag = flag - 1; flag = flag + 0; }
                 drain(q); }",
            ),
        ],
    ),
    // Sibling: a loop whose body publishes the entry's object on one path and
    // leaves it after the loop otherwise.
    (
        "LOOP_ONE_PATH",
        [
            (
                "exit edge first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 while (flag) { flag = flag - 1; flag = flag + 0; if (flag == 3) {
                 mk_list_add(&x->_head, &q->items); break; } }
                 drain(q); }",
            ),
            (
                "break first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 while (flag) { if (flag == 3) { mk_list_add(&x->_head, &q->items); break; }
                 flag = flag - 1; flag = flag + 0; flag = flag + 0; }
                 drain(q); }",
            ),
        ],
    ),
    // Near miss: no drain at all.
    (
        "NO_DRAIN",
        [
            (
                "unpublished arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { flag = flag + 1; flag = flag + 2; mk_list_add(&x->_head, &q->items); }
                 q_use(q); }",
            ),
            (
                "published arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { mk_list_add(&x->_head, &q->items); }
                 else { flag = flag + 1; flag = flag + 2; flag = flag + 3; } q_use(q); }",
            ),
        ],
    ),
    // Near miss: the publishing arm unlinks again before the join.
    (
        "UNLINKED",
        [
            (
                "plain arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { flag = flag + 1; flag = flag + 2; mk_list_add(&x->_head, &q->items);
                 mk_list_del(&x->_head); }
                 drain(q); }",
            ),
            (
                "unlinking arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { mk_list_add(&x->_head, &q->items); mk_list_del(&x->_head); }
                 else { flag = flag + 1; flag = flag + 2; flag = flag + 3; flag = flag + 4; }
                 drain(q); }",
            ),
        ],
    ),
    // Near miss: the one-arm publication released after the drain.
    (
        "RELEASE_AFTER",
        [
            (
                "unpublished arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { flag = flag + 1; flag = flag + 2; mk_list_add(&x->_head, &q->items); }
                 drain(q); q_free(x); }",
            ),
            (
                "published arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { mk_list_add(&x->_head, &q->items); }
                 else { flag = flag + 1; flag = flag + 2; flag = flag + 3; } drain(q); q_free(x); }",
            ),
        ],
    ),
    // Near miss: the one-arm publication used after the drain.
    (
        "USE_AFTER",
        [
            (
                "unpublished arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { flag = flag + 1; flag = flag + 2; mk_list_add(&x->_head, &q->items); }
                 drain(q); q_use(x); }",
            ),
            (
                "published arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { mk_list_add(&x->_head, &q->items); }
                 else { flag = flag + 1; flag = flag + 2; flag = flag + 3; } drain(q); q_use(x); }",
            ),
        ],
    ),
    // Near miss: published on both arms (the must set holds it), used after
    // the drain.
    (
        "BOTH_ARMS_USE_AFTER",
        [
            (
                "then arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { mk_list_add(&x->_head, &q->items); }
                 else { flag = flag + 1; flag = flag + 2; flag = flag + 3; mk_list_add(&x->_head, &q->items); }
                 drain(q); q_use(x); }",
            ),
            (
                "else arm first",
                "void subject(struct queue *q, int flag) { struct item *x = q_alloc(); if (!x) return;
                 if (flag) { flag = flag + 1; flag = flag + 2; flag = flag + 3; mk_list_add(&x->_head, &q->items); }
                 else { mk_list_add(&x->_head, &q->items); }
                 drain(q); q_use(x); }",
            ),
        ],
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

const EXIT_WITHHELD: &str =
    "exit withholds a possibly-live obligation whose effect is unresolved and unreported";

/// `x`'s acquisition, on the body's first line (card
/// MEMORY-MODEL-COMPAT-LAYER: lines are computed, not written).
fn release_after_escape() -> String {
    format!(
        "ReleaseAfterEscape {{ acquisition_line: {} }}",
        body_line(0)
    )
}

/// Card FORGET-MARK-BORROWED-USE: rule 43's refusal of `q_use(x)` after the
/// drain, at the drain's line (the body's `k`-th).
fn use_after_drain(k: usize) -> String {
    format!(
        "borrowed actual `x` of `q_use` may denote an object the ElementsReleased \
         clause of `drain` at line {} released (forget-marked-use)",
        body_line(k)
    )
}

/// The pinned rows, by shape, in the order of [`SHAPES`]' two programs.
fn expected(shape: &str) -> [(AnalysisStatus, usize, Vec<String>); 2] {
    use AnalysisStatus::{Safe, Unknown, Unsafe};
    let exit = || EXIT_WITHHELD.to_owned();
    match shape {
        "JOINED" => [(Unsafe, 1, vec![exit()]), (Unsafe, 1, vec![exit()])],
        "BOTH_ARMS" => [(Safe, 0, vec![]), (Safe, 0, vec![])],
        "DRAIN_BEFORE_JOIN" => [(Unsafe, 1, vec![exit()]), (Unsafe, 1, vec![exit()])],
        "LOOP_CARRIED" => [(Safe, 0, vec![]), (Safe, 0, vec![])],
        "LOOP_ONE_PATH" => [(Unsafe, 1, vec![exit()]), (Unsafe, 1, vec![exit()])],
        "NO_DRAIN" => [(Unsafe, 1, vec![]), (Unsafe, 1, vec![])],
        "UNLINKED" => [(Unsafe, 1, vec![]), (Unsafe, 1, vec![])],
        "RELEASE_AFTER" => [
            (Unsafe, 0, vec![release_after_escape()]),
            (Unsafe, 0, vec![release_after_escape()]),
        ],
        // Card FORGET-MARK-BORROWED-USE: the borrowed use after the drain
        // refuses (r91 pinned `USE_AFTER` without the reason and
        // `BOTH_ARMS_USE_AFTER` `Safe`).
        "USE_AFTER" => [
            (Unsafe, 1, vec![use_after_drain(2), exit()]),
            (Unsafe, 1, vec![use_after_drain(2), exit()]),
        ],
        "BOTH_ARMS_USE_AFTER" => [
            (Unknown, 0, vec![use_after_drain(3)]),
            (Unknown, 0, vec![use_after_drain(3)]),
        ],
        other => panic!("no pin for {other}"),
    }
}

/// In probe mode, a line naming the program the next `QCORE_MARK_CENSUS`
/// lines belong to (the census itself records only the test's name).
fn census_marker(shape: &str, order: &str) {
    use std::io::Write as _;
    let Some(path) = std::env::var_os("QCORE_MARK_CENSUS") else {
        return;
    };
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)
        .expect("census stream");
    writeln!(file, "{{\"probe\":\"{shape} / {order}\"}}").expect("census marker");
}

/// Every shape's two programs, against their pins. With
/// `QCORE_FORGET_PUBLISHED_PROBE` set, the rows are printed instead.
#[test]
fn forget_published_rows_in_both_orders() {
    if std::env::var_os(CHILD).is_some() || !clang_available() {
        return;
    }
    let print = std::env::var_os("QCORE_FORGET_PUBLISHED_PROBE").is_some();
    let mut mismatches = Vec::new();
    for (shape, programs) in SHAPES {
        for ((order, body), (status, leaks, leaves)) in programs.iter().zip(expected(shape)) {
            if print {
                census_marker(shape, order);
            }
            let got = analysed(body);
            if print {
                eprintln!("PROBE {shape} / {order}: {got:?}");
            }
            let want = (status, leaks, leaves);
            if got != want {
                mismatches.push(format!("{shape} / {order}: got {got:?}, want {want:?}"));
            }
        }
    }
    if !print {
        assert!(mismatches.is_empty(), "{}", mismatches.join("\n"));
    }
}
