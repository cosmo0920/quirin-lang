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

//! Unit tests for `legacy_released_binding`, bound to
//! `QCore.ReleasedBindingCorrelation.refineVectors` and (card
//! LOOP-NULL-STORE-AFTER-RELEASE) `releaseVectors`.

use super::*;

const LEAN: &str = include_str!("../../../../proof/QCore/ReleasedBindingCorrelation.lean");

fn lean_refine_rows() -> Vec<(bool, bool, bool, bool, bool)> {
    lean_rows("def refineVectors")
}

fn lean_rows(definition: &str) -> Vec<(bool, bool, bool, bool, bool)> {
    let block = LEAN
        .split(definition)
        .nth(1)
        .and_then(|rest| rest.split('[').nth(1))
        .and_then(|rest| rest.split(']').next())
        .unwrap_or_else(|| panic!("{definition} in the Lean module"));
    block
        .lines()
        .filter_map(|line| {
            let start = line.find('(')?;
            let end = line.rfind(')')?;
            let cols: Vec<bool> = line[start + 1..end]
                .split(',')
                .map(|cell| match cell.trim() {
                    "true" => true,
                    "false" => false,
                    other => panic!("unexpected bool token {other}"),
                })
                .collect();
            assert_eq!(cols.len(), 5, "row {line}");
            Some((cols[0], cols[1], cols[2], cols[3], cols[4]))
        })
        .collect()
}

#[test]
fn refine_vectors_match_lean_row_for_row() {
    let lean_rows = lean_refine_rows();
    assert_eq!(lean_rows.len(), REFINE_VECTORS.len());
    for (idx, (&rust_row, &lean_row)) in REFINE_VECTORS.iter().zip(&lean_rows).enumerate() {
        assert_eq!(rust_row, lean_row, "row {idx} differs from Lean");
        let (summary, has_released, has_other, bound_while_released, expected) = rust_row;
        let status = (if has_released { RELEASED } else { 0 }) | (if has_other { LIVE } else { 0 });
        assert_eq!(
            strips_released(summary, status, bound_while_released),
            expected,
            "strips_released mismatch on row {idx}: {rust_row:?}"
        );
    }
}

#[test]
fn clear_after_release_drops_released_binding_for_cleared_var_only() {
    let mut state = AbstractState::default();
    state.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            ..AbstractPointer::default()
        },
    );
    state.pointers.insert(
        "q".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            ..AbstractPointer::default()
        },
    );
    state.resources.insert(1, RELEASED);
    mark_released(&mut state, 1);
    assert!(state.released_bindings.contains(&("p".to_owned(), 1)));
    assert!(state.released_bindings.contains(&("q".to_owned(), 1)));

    // Clear `p = NULL`.
    let before_pointers = state.pointers.clone();
    let before_resources = state.resources.clone();
    let before_bindings = state.released_bindings.clone();
    let before_escaped = state.escaped_bindings.clone();
    state.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            may_be_null: true,
            ..AbstractPointer::default()
        },
    );
    transfer(
        &LegacyInstruction::Clear {
            destination: "p".to_owned(),
        },
        &before_pointers,
        &before_resources,
        &before_bindings,
        &before_escaped,
        &mut state,
    );
    assert!(!state.released_bindings.contains(&("p".to_owned(), 1)));
    assert!(state.released_bindings.contains(&("q".to_owned(), 1)));

    // Join with a live path where both `p` and `q` still target site 1.
    let mut live_path = AbstractState::default();
    live_path.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            ..AbstractPointer::default()
        },
    );
    live_path.pointers.insert(
        "q".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            ..AbstractPointer::default()
        },
    );
    live_path.resources.insert(1, LIVE);
    state.join(&live_path, &BTreeSet::new());
    assert_eq!(state.resources.get(&1).copied(), Some(LIVE | RELEASED));

    // Refining `q != NULL` must preserve RELEASED (q was never cleared).
    let mut q_nonnull = state.clone();
    refine_non_null(&mut q_nonnull, "q", 1);
    assert_eq!(q_nonnull.resources.get(&1).copied(), Some(LIVE | RELEASED));

    // Refining `p != NULL` strips RELEASED (p was cleared on the released path).
    let mut p_nonnull = state;
    refine_non_null(&mut p_nonnull, "p", 1);
    assert_eq!(p_nonnull.resources.get(&1).copied(), Some(LIVE));
}

#[test]
fn release_vectors_match_lean_row_for_row() {
    let lean_rows = lean_rows("def releaseVectors");
    assert_eq!(lean_rows.len(), RELEASE_VECTORS.len());
    for (idx, (&rust_row, &lean_row)) in RELEASE_VECTORS.iter().zip(&lean_rows).enumerate() {
        assert_eq!(rust_row, lean_row, "row {idx} differs from Lean");
        let (nullable, escape, may_be_null, refine, expected) = rust_row;
        assert_eq!(
            release_strips(nullable, escape, may_be_null, refine),
            expected,
            "release_strips mismatch on row {idx}: {rust_row:?}"
        );
    }
}

/// The loop head of `for (...) { k_free(p); p = NULL; }`: the entry path
/// holds site 1 live through `p`, the back edge released it and cleared `p`.
fn loop_head() -> AbstractState {
    let mut entry = AbstractState::default();
    entry.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            may_be_null: true,
            ..AbstractPointer::default()
        },
    );
    entry.resources.insert(1, LIVE);
    let mut back_edge = AbstractState::default();
    back_edge.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            may_be_null: true,
            ..AbstractPointer::default()
        },
    );
    back_edge.resources.insert(1, RELEASED);
    entry.join(&back_edge, &BTreeSet::new());
    entry
}

#[test]
fn a_null_accepting_release_after_a_back_edge_store_reads_through_null() {
    let head = loop_head();
    let p = head.pointers["p"].clone();
    assert_eq!(head.resources[&1], LIVE | RELEASED);
    assert!(head.released_bindings.is_empty());
    // The release through `p` reads the site as live.
    assert_eq!(
        release_status(&head, "p", &p, 1, LIVE | RELEASED, true, false),
        LIVE
    );
    // A non-null contract, a release vs mismatched status bit, a non-null
    // binding: the status whole.
    assert_eq!(
        release_status(&head, "p", &p, 1, LIVE | RELEASED, false, false),
        LIVE | RELEASED
    );
    // An escape does not strip RELEASED (it only strips ESCAPED).
    assert_eq!(
        release_status(&head, "p", &p, 1, LIVE | RELEASED, true, true),
        LIVE | RELEASED
    );
    let never_null = AbstractPointer {
        may_be_null: false,
        ..p.clone()
    };
    assert_eq!(
        release_status(&head, "p", &never_null, 1, LIVE | RELEASED, true, false),
        LIVE | RELEASED
    );
    // A released path that still binds `p` to the site keeps the accusation.
    let mut bound = head.clone();
    bound.released_bindings.insert(("p".to_owned(), 1));
    assert_eq!(
        release_status(&bound, "p", &p, 1, LIVE | RELEASED, true, false),
        LIVE | RELEASED
    );
    // A release through `q`, which no store cleared, keeps it too.
    let mut aliased = head.clone();
    aliased.pointers.insert("q".to_owned(), p.clone());
    aliased.released_bindings.insert(("q".to_owned(), 1));
    assert_eq!(
        release_status(&aliased, "q", &p, 1, LIVE | RELEASED, true, false),
        LIVE | RELEASED
    );
    // A site released on every path has nothing else to read.
    assert_eq!(
        release_status(&head, "p", &p, 1, RELEASED, true, false),
        RELEASED
    );
    // A summary generation keeps its status whole.
    let summary = crate::loop_generations::older(1);
    let generation = AbstractPointer {
        targets: BTreeSet::from([summary]),
        ..p.clone()
    };
    assert_eq!(
        release_status(
            &head,
            "p",
            &generation,
            summary,
            LIVE | RELEASED,
            true,
            false
        ),
        LIVE | RELEASED
    );
}

/// The loop head of `for (...) { k_take(p); p = NULL; }`: the entry path
/// holds site 1 live through `p`, the back edge consumed it (`ESCAPED`) and
/// cleared `p`.
fn escape_loop_head() -> AbstractState {
    let mut entry = AbstractState::default();
    entry.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            may_be_null: true,
            ..AbstractPointer::default()
        },
    );
    entry.resources.insert(1, LIVE);
    let mut back_edge = AbstractState::default();
    back_edge.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            may_be_null: true,
            ..AbstractPointer::default()
        },
    );
    back_edge.resources.insert(1, ESCAPED);
    entry.join(&back_edge, &BTreeSet::new());
    entry
}

#[test]
fn a_null_accepting_escape_after_a_back_edge_store_reads_through_null() {
    let head = escape_loop_head();
    let p = head.pointers["p"].clone();
    assert_eq!(head.resources[&1], LIVE | ESCAPED);
    assert!(head.escaped_bindings.is_empty());
    // The null-accepting consumption through `p` reads the site as live.
    assert_eq!(
        release_status(&head, "p", &p, 1, LIVE | ESCAPED, true, true),
        LIVE
    );
    // A non-null consumption contract keeps ESCAPED.
    assert_eq!(
        release_status(&head, "p", &p, 1, LIVE | ESCAPED, false, true),
        LIVE | ESCAPED
    );
    // A release does not strip ESCAPED.
    assert_eq!(
        release_status(&head, "p", &p, 1, LIVE | ESCAPED, true, false),
        LIVE | ESCAPED
    );
    // A non-null binding keeps ESCAPED.
    let never_null = AbstractPointer {
        may_be_null: false,
        ..p.clone()
    };
    assert_eq!(
        release_status(&head, "p", &never_null, 1, LIVE | ESCAPED, true, true),
        LIVE | ESCAPED
    );
    // An escaped path that still binds `p` to the site keeps the conflict.
    let mut bound = head.clone();
    bound.escaped_bindings.insert(("p".to_owned(), 1));
    assert_eq!(
        release_status(&bound, "p", &p, 1, LIVE | ESCAPED, true, true),
        LIVE | ESCAPED
    );
    // A consumption through un-cleared alias `q` keeps the conflict.
    let mut aliased = head.clone();
    aliased.pointers.insert("q".to_owned(), p.clone());
    aliased.escaped_bindings.insert(("q".to_owned(), 1));
    assert_eq!(
        release_status(&aliased, "q", &p, 1, LIVE | ESCAPED, true, true),
        LIVE | ESCAPED
    );
    // A site escaped on every path has nothing else to read.
    assert_eq!(
        release_status(&head, "p", &p, 1, ESCAPED, true, true),
        ESCAPED
    );
    // A site with LIVE | RELEASED | ESCAPED still keeps RELEASED after
    // stripping ESCAPED, so the custody conflict remains.
    assert_eq!(
        release_status(&head, "p", &p, 1, LIVE | RELEASED | ESCAPED, true, true),
        LIVE | RELEASED
    );
    // A summary generation keeps its status whole.
    let summary = crate::loop_generations::older(1);
    let generation = AbstractPointer {
        targets: BTreeSet::from([summary]),
        ..p.clone()
    };
    assert_eq!(
        release_status(
            &head,
            "p",
            &generation,
            summary,
            LIVE | ESCAPED,
            true,
            true
        ),
        LIVE | ESCAPED
    );
}

#[test]
fn clear_after_escape_drops_escaped_binding_for_cleared_var_only() {
    let mut state = AbstractState::default();
    state.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            ..AbstractPointer::default()
        },
    );
    state.pointers.insert(
        "q".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            ..AbstractPointer::default()
        },
    );
    state.resources.insert(1, LIVE);

    // Transition site 1 from LIVE -> ESCAPED via transfer hook.
    let before_pointers = state.pointers.clone();
    let before_resources = state.resources.clone();
    let before_released = state.released_bindings.clone();
    let before_escaped = state.escaped_bindings.clone();
    state.resources.insert(1, ESCAPED);
    transfer(
        &LegacyInstruction::Nop,
        &before_pointers,
        &before_resources,
        &before_released,
        &before_escaped,
        &mut state,
    );
    assert!(state.escaped_bindings.contains(&("p".to_owned(), 1)));
    assert!(state.escaped_bindings.contains(&("q".to_owned(), 1)));

    // Clear `p = NULL`.
    let before_pointers = state.pointers.clone();
    let before_resources = state.resources.clone();
    let before_released = state.released_bindings.clone();
    let before_escaped = state.escaped_bindings.clone();
    state.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            may_be_null: true,
            ..AbstractPointer::default()
        },
    );
    transfer(
        &LegacyInstruction::Clear {
            destination: "p".to_owned(),
        },
        &before_pointers,
        &before_resources,
        &before_released,
        &before_escaped,
        &mut state,
    );
    assert!(!state.escaped_bindings.contains(&("p".to_owned(), 1)));
    assert!(state.escaped_bindings.contains(&("q".to_owned(), 1)));

    // Join with a live path where both `p` and `q` still target site 1.
    let mut live_path = AbstractState::default();
    live_path.pointers.insert(
        "p".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            ..AbstractPointer::default()
        },
    );
    live_path.pointers.insert(
        "q".to_owned(),
        AbstractPointer {
            targets: BTreeSet::from([1]),
            ..AbstractPointer::default()
        },
    );
    live_path.resources.insert(1, LIVE);
    state.join(&live_path, &BTreeSet::new());
    assert_eq!(state.resources.get(&1).copied(), Some(LIVE | ESCAPED));

    // Refining `q != NULL` must preserve ESCAPED (q was never cleared).
    let mut q_nonnull = state.clone();
    refine_non_null(&mut q_nonnull, "q", 1);
    assert_eq!(q_nonnull.resources.get(&1).copied(), Some(LIVE | ESCAPED));

    // Refining `p != NULL` strips ESCAPED (p was cleared on the escaped path).
    let mut p_nonnull = state;
    refine_non_null(&mut p_nonnull, "p", 1);
    assert_eq!(p_nonnull.resources.get(&1).copied(), Some(LIVE));
}
