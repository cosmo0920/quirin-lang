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

//! Card CB-1 (rule 74q): `stored_sites` against `SINK_VECTORS`, the vectors
//! `QCore.UnsanctionedStoreSink.sinkVectors` states row for row.

use super::super::RELEASED;
use super::*;

fn state(live: &[usize], released: &[usize]) -> AbstractState {
    let mut state = AbstractState::default();
    for site in live {
        state.resources.insert(*site, LIVE);
    }
    for site in released {
        state.resources.insert(*site, RELEASED);
    }
    state
}

#[test]
fn sink_vectors_hold() {
    for (label, live, released, binding, withheld) in SINK_VECTORS {
        let state = state(live, released);
        let pointer = binding.map(|(targets, unknown)| AbstractPointer {
            targets: targets.iter().copied().collect(),
            unknown,
            ..AbstractPointer::default()
        });
        assert_eq!(
            stored_sites(&state, pointer.as_ref()),
            withheld.iter().copied().collect::<BTreeSet<_>>(),
            "{label}"
        );
    }
}

#[test]
fn the_vectors_are_the_lean_rows() {
    // `QCore.UnsanctionedStoreSink.sink_vector_count`.
    assert_eq!(SINK_VECTORS.len(), 7);
}

#[test]
fn withholding_only_adds_unresolved_sites() {
    let mut marked = state(&[1, 2], &[3]);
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
