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

//! Card FORGET-PUBLISHED-STALE-MARK: the may-published set, the forget over
//! it in both arrival orders, the replay cut, and their mechanical binding to
//! `proof/QCore/ForgetPublishedJoin.lean`.

use std::collections::BTreeSet;

use super::super::container_publication::element_release::forget_published;
use super::super::{ESCAPED, LIVE};
use super::*;

const LEAN: &str = include_str!("../../../../proof/QCore/ForgetPublishedJoin.lean");

/// The identity every vector is about.
const X: usize = 0;

/// The Lean table, parsed row by row.
fn lean_vectors() -> Vec<[bool; 5]> {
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
            cells.try_into().expect("five cells")
        })
        .collect()
}

/// One arm's state at the join: `x` live, published into the caller's list
/// or not (`QCore.ForgetPublishedJoin.path`).
fn arm(published: bool) -> AbstractState {
    let mut state = AbstractState::default();
    state.resources.insert(X, LIVE);
    if published {
        state.resources.insert(X, ESCAPED);
        publish(&mut state, X);
    }
    state
}

/// The base forget: the must-published set alone.
fn forget_base(state: &mut AbstractState) {
    let published = std::mem::take(&mut state.published);
    state.unresolved_effect_sites.extend(published);
}

/// The work list at the drain (`QCore.ForgetPublishedJoin.settle`): the first
/// arrival alone, then the join, both outputs accumulated.
fn settle(
    forget: fn(&mut AbstractState),
    first: &AbstractState,
    second: &AbstractState,
) -> AbstractState {
    let mut early = first.clone();
    forget(&mut early);
    let mut joined = first.clone();
    joined.join(second, &BTreeSet::new());
    forget(&mut joined);
    early.join(&joined, &BTreeSet::new());
    early
}

fn marked(state: &AbstractState) -> bool {
    state.unresolved_effect_sites.contains(&X)
}

/// `VECTORS` is `QCore.ForgetPublishedJoin.vectors`, and the Rust forget
/// reproduces every row: the base read the order, the forget now marks `x`
/// in both orders exactly when some arm published it, and the settled
/// accumulated output is the forget of the join.
#[test]
fn the_vectors_are_the_lean_table() {
    let lean = lean_vectors();
    assert_eq!(lean.len(), VECTORS.len());
    for (row, lean) in VECTORS.iter().zip(lean) {
        let (first, second, base_first, base_second, now) = *row;
        assert_eq!([first, second, base_first, base_second, now], lean);
        let (a, b) = (arm(first), arm(second));
        assert_eq!(marked(&settle(forget_base, &a, &b)), base_first, "{row:?}");
        assert_eq!(marked(&settle(forget_base, &b, &a)), base_second, "{row:?}");
        let ab = settle(forget_published, &a, &b);
        let ba = settle(forget_published, &b, &a);
        assert_eq!(marked(&ab), now, "{row:?}");
        assert_eq!(ab, ba, "{row:?}: the settled output reads the order");
        let mut joined = a.clone();
        joined.join(&b, &BTreeSet::new());
        forget_published(&mut joined);
        assert_eq!(ab, joined, "{row:?}: not the forget of the join");
    }
    assert!(LEAN.contains("def forget (s : St) : St := ⟨false, false, s.mark || s.may || s.must⟩"));
    assert!(LEAN.contains(
        "def join (a b : St) : St := ⟨a.must && b.must, a.may || b.may, a.mark || b.mark⟩"
    ));
}

/// The join keeps `published` by intersection and `published_may` by union,
/// and `published_may` is a superset of `published`.
#[test]
fn the_join_is_intersection_and_union() {
    let mut state = arm(true);
    state.join(&arm(false), &BTreeSet::new());
    assert!(state.published.is_empty());
    assert_eq!(state.published_may, BTreeSet::from([X]));
    let mut both = arm(true);
    both.join(&arm(true), &BTreeSet::new());
    assert_eq!(both.published, BTreeSet::from([X]));
    assert!(both.published.is_subset(&both.published_may));
}

/// An unlink restores the object on this path: neither set holds it, and a
/// later forget does not mark it.
#[test]
fn an_unpublished_site_is_not_forgotten() {
    let mut state = arm(true);
    unpublish(&mut state, X);
    state.resources.insert(X, LIVE);
    assert!(state.published.is_empty() && state.published_may.is_empty());
    forget_published(&mut state);
    assert!(!marked(&state));
}

/// The forget clears both sets.
#[test]
fn the_forget_clears_both_sets() {
    let mut state = arm(false);
    state.join(&arm(true), &BTreeSet::new());
    forget_published(&mut state);
    assert!(marked(&state));
    assert!(state.published.is_empty() && state.published_may.is_empty());
}

/// The replay cut fires only in a function that applies a clause, and only
/// on a state that may-publishes the identity
/// (`QCore.ForgetPublishedJoin.cut`).
#[test]
fn the_cut_reads_the_may_published_set() {
    let published = arm(true);
    let open = arm(false);
    assert!(cuts(true, &published, X));
    assert!(!cuts(true, &open, X));
    assert!(!cuts(false, &published, X));
    assert!(!cuts(true, &published, X + 1));
}
