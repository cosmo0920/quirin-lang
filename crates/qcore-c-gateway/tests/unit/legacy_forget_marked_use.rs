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

//! Card FORGET-MARK-BORROWED-USE: the forget marks' transfer, join and
//! generation shift.

use super::*;

fn clause(line: usize) -> (usize, String) {
    (line, "drain".to_owned())
}

#[test]
fn the_mark_reaches_contained_and_linked_objects() {
    let mut state = AbstractState::default();
    state.contained.insert(1, BTreeSet::from([2]));
    state.field_links.insert(
        2,
        BTreeMap::from([("next".to_owned(), BTreeSet::from([3]))]),
    );
    mark(&mut state, &BTreeSet::from([1]), 23, "drain");
    assert_eq!(
        state.forget_marked.keys().copied().collect::<Vec<_>>(),
        [1, 2, 3]
    );
    assert!(
        state
            .forget_marked
            .values()
            .all(|clauses| *clauses == BTreeSet::from([clause(23)]))
    );
}

#[test]
fn the_join_is_the_union() {
    let mut one = BTreeMap::from([(1, BTreeSet::from([clause(23)]))]);
    let other = BTreeMap::from([
        (1, BTreeSet::from([clause(25)])),
        (2, BTreeSet::from([clause(25)])),
    ]);
    join(&mut one, &other);
    assert_eq!(one[&1], BTreeSet::from([clause(23), clause(25)]));
    assert_eq!(one[&2], BTreeSet::from([clause(25)]));
    let empty = BTreeMap::new();
    let before = one.clone();
    join(&mut one, &empty);
    assert_eq!(one, before);
}

#[test]
fn a_generation_shift_moves_the_mark() {
    let mut state = AbstractState::default();
    state.forget_marked.insert(4, BTreeSet::from([clause(23)]));
    rename(&mut state, 4, 9);
    assert!(!state.forget_marked.contains_key(&4));
    assert_eq!(state.forget_marked[&9], BTreeSet::from([clause(23)]));
}

const LEAN: &str = include_str!("../../../../proof/QCore/ForgetMarkedUse.lean");

/// The identity every vector is about, and the earlier generation a shift
/// moves it to.
const X: usize = 0;
const EARLIER: usize = 7;

/// The Lean table, parsed row by row.
fn lean_vectors() -> Vec<[bool; 7]> {
    let start = LEAN.find("def vectors").expect("the Lean table is defined");
    let body = &LEAN[start..];
    let body = &body[body.find(":= [").expect("the table opens") + 4..];
    let body = &body[..body.find(']').expect("the table closes")];
    body.lines()
        .map(str::trim)
        .filter(|line| line.starts_with('('))
        .map(|line| {
            let cells = line
                .trim_start_matches('(')
                .trim_end_matches(',')
                .trim_end_matches(')')
                .split(',')
                .map(|cell| match cell.trim() {
                    "true" => true,
                    "false" => false,
                    other => panic!("not a Boolean: {other}"),
                })
                .collect::<Vec<_>>();
            cells.try_into().expect("seven cells")
        })
        .collect()
}

/// The Rust forget at a clause, as `container_publication::apply_with` runs
/// it (`QCore.ForgetMarkedUse.forget`).
fn drain(state: &mut AbstractState) {
    let withdrawn = withdrawn(state);
    super::super::container_publication::element_release::forget_published(state);
    mark(state, &withdrawn, 23, "drain");
}

/// One path: `x` live, published or not, drained or not
/// (`QCore.ForgetMarkedUse.atUse`'s `arm`).
fn arm(published: bool, drained: bool) -> AbstractState {
    let mut state = AbstractState::default();
    state.resources.insert(X, super::super::LIVE);
    if published {
        state.resources.insert(X, super::super::ESCAPED);
        super::super::forget_published_route::publish(&mut state, X);
    }
    if drained {
        drain(&mut state);
    }
    state
}

/// `vectors` is `QCore.ForgetMarkedUse.vectors`, and the Rust transfer, join
/// and generation shift reproduce every row's mark; a marked identity is
/// what `uses` refuses.
#[test]
fn the_vectors_are_the_lean_table() {
    let lean = lean_vectors();
    assert_eq!(lean.len(), 6);
    for row in lean {
        let [pub1, pub2, drain1, drain2, reacquired, marked, refused] = row;
        let mut state = arm(pub1, drain1);
        state.join(&arm(pub2, drain2), &BTreeSet::new());
        let carried = state.forget_marked.contains_key(&X);
        if reacquired {
            rename(&mut state, X, EARLIER);
            state.resources.insert(X, super::super::LIVE);
            assert_eq!(
                state.forget_marked.contains_key(&EARLIER),
                carried,
                "{row:?}"
            );
        }
        assert_eq!(state.forget_marked.contains_key(&X), marked, "{row:?}");
        assert_eq!(marked, refused, "{row:?}: a marked identity is refused");
    }
    assert!(
        LEAN.contains(
            "def forget (s : St) : St := ⟨false, s.marked || s.may, s.unresolved || s.may⟩"
        )
    );
    assert!(LEAN.contains("def shift (g : Gens) : Gens := ⟨fresh, join g.prev g.cur⟩"));
}

#[test]
fn the_reason_names_the_clause_and_the_use() {
    let text = description("q_use", "x", &BTreeSet::from([clause(23)]));
    assert_eq!(
        text,
        "borrowed actual `x` of `q_use` may denote an object the ElementsReleased clause of \
         `drain` at line 23 released (forget-marked-use)"
    );
}
