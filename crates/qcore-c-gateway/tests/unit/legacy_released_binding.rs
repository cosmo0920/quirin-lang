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
//! `QCore.ReleasedBindingCorrelation.refineVectors`.

use super::*;

const LEAN: &str = include_str!("../../../../proof/QCore/ReleasedBindingCorrelation.lean");

fn lean_refine_rows() -> Vec<(bool, bool, bool, bool, bool)> {
    let block = LEAN
        .split("def refineVectors")
        .nth(1)
        .and_then(|rest| rest.split('[').nth(1))
        .and_then(|rest| rest.split(']').next())
        .expect("refineVectors in the Lean module");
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
