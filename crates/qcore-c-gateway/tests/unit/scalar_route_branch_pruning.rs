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
//! Card FQ-77 (`SCALAR-ROUTE-BRANCH-PRUNING-UNPROVED`): the decision
//! `refine_pointer_null` makes for each binding shape and edge, bound to
//! `QCore.ScalarRouteBranchPruning.refine` by the single-source vectors
//! `tests/vectors/scalar_route_branch_pruning.vectors.json`.
//!
//! Each row builds the binding shape on a fresh `AbstractState` and runs the
//! real function. The two `infeasible` rows are the only arms that prune an
//! edge (`QCore.ScalarRouteBranchPruning.infeasible_iff`).

use super::*;
use qcore_schemas::contract::DerivedExtent;

const SITE: usize = 1;

/// The abstract state whose binding for `p` has the named shape.
fn state_for(binding: &str) -> AbstractState {
    let mut state = AbstractState::default();
    let pointer = match binding {
        "unbound" => return state,
        "derived" => AbstractPointer {
            targets: BTreeSet::from([SITE]),
            derivation: Derivation::Derived {
                extent: DerivedExtent::Interior,
                const_dropped: false,
                nullable: false,
                stepped: Stepped::No,
            },
            ..AbstractPointer::default()
        },
        "mixed" => AbstractPointer {
            targets: BTreeSet::from([SITE]),
            derivation: Derivation::Mixed,
            ..AbstractPointer::default()
        },
        "unknownOrMulti" => AbstractPointer {
            targets: BTreeSet::from([SITE, SITE + 1]),
            ..AbstractPointer::default()
        },
        // `T *p = NULL;` or `int flag = 0;`: no target, not unknown, and
        // `may_be_null` (`POINTER-EMPTY-TARGETS-INVARIANT-UNSTATED`'s
        // invariant; the decision does not read it).
        "emptyTargets" => AbstractPointer {
            may_be_null: true,
            ..AbstractPointer::default()
        },
        "knownNonNull" => AbstractPointer {
            targets: BTreeSet::from([SITE]),
            may_be_null: false,
            ..AbstractPointer::default()
        },
        "nullableSingle" => AbstractPointer {
            targets: BTreeSet::from([SITE]),
            may_be_null: true,
            ..AbstractPointer::default()
        },
        other => panic!("unknown Binding `{other}`"),
    };
    state.pointers.insert("p".to_owned(), pointer);
    state.resources.insert(SITE, LIVE);
    state
}

fn spelling(refinement: PointerRefinement) -> &'static str {
    match refinement {
        PointerRefinement::Refined => "refined",
        PointerRefinement::Infeasible => "infeasible",
        PointerRefinement::Unknown => "unknown",
    }
}

#[test]
fn fq77_refine_vectors_hold() {
    let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/scalar_route_branch_pruning.vectors.json"
    ));
    let mut harness = vf.harness();
    let rows = harness.assert_table(
        "refine",
        |row| {
            let mut state = state_for(row.str("binding"));
            spelling(refine_pointer_null(
                &mut state,
                "p",
                row.bool("assume_null"),
            ))
        },
        |row| row.expected_str(),
    );
    assert_eq!(rows.len(), 14, "seven binding shapes, two edges each");
    harness.finish();
}

/// The `unknownOrMulti` row's other spelling: an `unknown` binding with one
/// target answers exactly as a multi-target one.
#[test]
fn fq77_an_unknown_binding_answers_as_a_multi_target_one() {
    for assume_null in [true, false] {
        let mut state = state_for("knownNonNull");
        state.pointers.get_mut("p").expect("bound").unknown = true;
        assert_eq!(
            spelling(refine_pointer_null(&mut state, "p", assume_null)),
            "unknown"
        );
    }
}

/// A known non-null binding loses that status when its site is nullable, so
/// the null edge is kept (the `nullableSingle` arm).
#[test]
fn fq77_a_nullable_site_keeps_the_null_edge() {
    let mut state = state_for("knownNonNull");
    state.nullable_sites.insert(SITE);
    assert_eq!(
        spelling(refine_pointer_null(&mut state, "p", true)),
        "refined"
    );
}

/// An infeasible answer leaves the state as it found it, so the census's
/// patch (which keeps the edge and carries the refined state on) carries the
/// unrefined state.
#[test]
fn fq77_an_infeasible_answer_mutates_nothing() {
    for (binding, assume_null) in [("emptyTargets", false), ("knownNonNull", true)] {
        let mut state = state_for(binding);
        let before = state.clone();
        assert_eq!(
            spelling(refine_pointer_null(&mut state, "p", assume_null)),
            "infeasible"
        );
        assert!(state == before, "{binding}: the state changed");
    }
}
