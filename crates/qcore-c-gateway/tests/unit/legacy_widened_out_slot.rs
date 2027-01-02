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

//! Card **CUSTODY-BREAKAGE-OUT-PARAMETER-SINK**: unit tests for co-liveness
//! tracking, deferred widening, multi-site out-slot observation, and the
//! single-source decision vectors `tests/vectors/widened_out_slot_delivery.vectors.json`.

use super::super::{Derivation, RELEASED, SiteDisposition};
use super::*;
use crate::decision_vectors;

#[test]
fn decision_vectors_hold() {
    let vf = decision_vectors::VectorFile::from_json(include_str!(
        "../vectors/widened_out_slot_delivery.vectors.json"
    ));
    let mut harness = vf.harness();
    let rows = harness.assert_table(
        "slot",
        |row| {
            slot_deliverable(&SlotQuery {
                sanctioned: row.bool("sanctioned"),
                known: row.bool("known"),
                identity_derivation: row.bool("identity_derivation"),
                non_empty: row.bool("non_empty"),
                mutually_exclusive: row.bool("mutually_exclusive"),
                all_live: row.bool("all_live"),
                all_fresh: row.bool("all_fresh"),
                all_kind_match: row.bool("all_kind_match"),
                nullability_ok: row.bool("nullability_ok"),
                disjoint_claims: row.bool("disjoint_claims"),
            })
        },
        decision_vectors::VectorRow::expected_bool,
    );
    assert_eq!(rows.len(), 11);
    harness.finish();
}

#[test]
fn record_co_live_is_noop_when_untracked() {
    let mut state = AbstractState::default();
    state.resources.insert(1, LIVE);
    record_co_live(&mut state, 2);
    assert!(state.co_live.is_empty());
}

#[test]
fn record_co_live_marks_existing_live_and_self_reacquisition() {
    let mut state = AbstractState {
        track_co_live: true,
        ..AbstractState::default()
    };
    state.resources.insert(1, LIVE);
    state.resources.insert(2, RELEASED);

    record_co_live(&mut state, 3);
    assert!(state.co_live.contains(&(1, 3)));
    assert!(!state.co_live.contains(&(2, 3)));

    record_co_live(&mut state, 1);
    assert!(state.co_live.contains(&(1, 1)));
}

#[test]
fn mutually_exclusive_join_defers_widening_past_eight_targets() {
    let mut joined = AbstractState {
        track_co_live: true,
        ..AbstractState::default()
    };
    for site in 1..=12 {
        let mut branch = AbstractState {
            track_co_live: true,
            ..AbstractState::default()
        };
        record_co_live(&mut branch, site);
        branch.resources.insert(site, LIVE);
        branch.pointers.insert(
            "t".to_owned(),
            AbstractPointer {
                targets: BTreeSet::from([site]),
                unknown: false,
                may_be_null: true,
                derivation: Derivation::Identity,
            },
        );
        if site == 1 {
            joined = branch;
        } else {
            joined.join_with_options(&branch, &BTreeSet::new(), &BTreeSet::new(), true);
        }
    }
    assert!(!joined.widened);
    let ptr = joined.pointers.get("t").expect("t bound");
    assert!(!ptr.unknown);
    assert_eq!(ptr.targets.len(), 12);
    assert!(exemptible_out_pointer(&joined, ptr));
    let observed = observe_multi_site(&joined, ptr, &BTreeMap::new());
    match observed {
        OutSlotValue::MutuallyExclusiveSites(sites) => {
            assert_eq!(sites.len(), 12);
            assert!(
                sites
                    .iter()
                    .all(|s| s.disposition == SiteDisposition::Live && s.nullable)
            );
        }
        other => panic!("expected MutuallyExclusiveSites, got {other:?}"),
    }
}

#[test]
fn co_live_targets_fail_closed_in_widening_exemption_and_observation() {
    let mut state = AbstractState {
        track_co_live: true,
        ..AbstractState::default()
    };
    state.resources.insert(1, LIVE);
    record_co_live(&mut state, 2);
    state.resources.insert(2, LIVE);
    let ptr = AbstractPointer {
        targets: BTreeSet::from([1, 2]),
        unknown: false,
        may_be_null: false,
        derivation: Derivation::Identity,
    };
    assert!(!are_mutually_exclusive(&state.co_live, &ptr.targets));
    assert!(!can_defer_widening(&ptr, &state.co_live));
    assert!(!exemptible_out_pointer(&state, &ptr));
    assert_eq!(
        observe_multi_site(&state, &ptr, &BTreeMap::new()),
        OutSlotValue::Ambiguous
    );
}
