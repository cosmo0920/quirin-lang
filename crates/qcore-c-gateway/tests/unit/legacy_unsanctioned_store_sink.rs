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

//! Card CB-1 (rule 74q): `stored_sites` against the single-source decision
//! vectors `tests/vectors/unsanctioned_store_sink.vectors.json`, which the
//! generated `QCore.Vectors.UnsanctionedStoreSinkVectors` decides with
//! `withheldSite`.

use super::super::RELEASED;
use super::*;
use crate::decision_vectors;

/// The site a row asks about is 1; site 2 is another live identity, the
/// binding's target when the row says the site is not among them.
fn state(live: bool) -> AbstractState {
    let mut state = AbstractState::default();
    state
        .resources
        .insert(1, if live { LIVE } else { RELEASED });
    state.resources.insert(2, LIVE);
    state
}

#[test]
fn decision_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/unsanctioned_store_sink.vectors.json"
    ));
    let mut harness = vf.harness();
    let rows = harness.assert_table(
        "site",
        |row| {
            let state = state(row.bool("live"));
            let pointer = row.bool("bound").then(|| AbstractPointer {
                // A widened binding has its targets cleared by the join.
                targets: if row.bool("unknown") && !row.bool("in_targets") {
                    BTreeSet::new()
                } else if row.bool("in_targets") {
                    BTreeSet::from([1])
                } else {
                    BTreeSet::from([2])
                },
                unknown: row.bool("unknown"),
                ..AbstractPointer::default()
            });
            stored_sites(&state, pointer.as_ref()).contains(&1)
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 7);
    harness.finish();
}

#[test]
fn a_widened_store_withholds_every_live_site() {
    // The cm_utils_variant_convert shape, whole sets: three live variants and a
    // released one behind a binding the join widened.
    let mut state = state(true);
    state.resources.insert(3, LIVE);
    state.resources.insert(4, RELEASED);
    let widened = AbstractPointer {
        unknown: true,
        ..AbstractPointer::default()
    };
    assert_eq!(
        stored_sites(&state, Some(&widened)),
        BTreeSet::from([1, 2, 3])
    );
    assert!(stored_sites(&state, None).is_empty());
}

#[test]
fn withholding_only_adds_unresolved_sites() {
    let mut marked = state(true);
    marked.resources.insert(3, RELEASED);
    marked.unresolved_effect_sites.insert(4);
    let before = marked.clone();
    withhold(&mut marked, &BTreeSet::from([1]));
    assert_eq!(marked.resources, before.resources);
    assert!(
        marked
            .unresolved_effect_sites
            .is_superset(&before.unresolved_effect_sites)
    );
    assert_eq!(
        marked.unresolved_effect_sites,
        BTreeSet::from([1, 4]),
        "only the stored site is added"
    );
    let mut untouched = before.clone();
    withhold(&mut untouched, &BTreeSet::new());
    assert_eq!(untouched, before);
}
