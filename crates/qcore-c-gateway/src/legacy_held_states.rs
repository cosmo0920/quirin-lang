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

//! Card **OP-STATE-FOLD-PER-ROW-READS** (gateway rule 14e): the states a
//! constructor stated of the objects a body tracks, and the only way to read
//! one.
//!
//! The run's fold (`qcore_audit::callback_member_fold`) demotes a row that
//! read a stated state the run's stores do not keep. A row it does not demote
//! must therefore have read none, so a read that is not recorded would be a
//! false `Safe`. The map is private to this module: a caller learns what a
//! state **is** only from [`HeldStates::read_member`],
//! [`HeldStates::read_discriminant`] and [`HeldStates::take_owned_member`],
//! and each records the read
//! ([`crate::contract_dependencies::state_read`]) before it answers. The other
//! methods answer no state: they add one, drop some, or say that a site has
//! one (`legacy_correlated_guard.rs`, which then refuses). The unit test
//! `every_method_is_classified` holds the list, so a method added here is
//! refused until it says which it is.

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract_consultation::DecidedValues;

use super::callback_route::Registration;
use super::constructed_route::{ConstructedOperands, ObjectState};
use crate::constructed_state::{Stable, reachable};
use crate::contract_dependencies::state_read;

/// One held state, with the constructor declaration that stated it.
#[derive(Clone, Debug, PartialEq, Eq)]
struct Held {
    state: ObjectState,
    declaration: String,
}

/// The held states, by site and member. Empty in every function that calls no
/// constructor with a stated state.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct HeldStates {
    held: BTreeMap<(usize, String), Held>,
}

fn path_of(key: &str) -> &str {
    key.split_once('.').map_or(key, |(_, path)| path)
}

impl HeldStates {
    /// The callbacks `function`'s work reads in the member `key` of the
    /// object at `site`. Recorded.
    pub(super) fn read_member(
        &self,
        function: &str,
        site: usize,
        key: &str,
    ) -> Option<&Registration> {
        let held = self.held.get(&(site, key.to_owned()))?;
        state_read(function, &held.declaration, Some(key), None);
        match &held.state {
            ObjectState::Member(registration) => Some(registration),
            _ => None,
        }
    }

    /// The values `function`'s work reads the discriminant `key` of the
    /// object at `site` to hold: the stated one, closed under what this
    /// unit's stores (`stable`) make of it. Recorded with those values and
    /// the `mask` the reader compares them under, since another unit's stores
    /// may make more of it.
    pub(super) fn read_discriminant(
        &self,
        function: &str,
        site: usize,
        key: &str,
        stable: &Stable,
        mask: u64,
    ) -> Option<BTreeSet<i64>> {
        let held = self.held.get(&(site, key.to_owned()))?;
        let ObjectState::Discriminant(value) = held.state else {
            state_read(function, &held.declaration, Some(key), None);
            return None;
        };
        let values = reachable(value, stable);
        let decided = DecidedValues {
            values: values.clone(),
            mask,
        };
        state_read(function, &held.declaration, Some(key), Some(decided));
        Some(values)
    }

    /// Take the owned-member state (rule 96) at the path `member` off one of
    /// `sites`: whether one held it. Recorded as a read of every member the
    /// declaration states, since what the member holds was decided by the
    /// discriminant and its own stores are not classified.
    pub(super) fn take_owned_member(
        &mut self,
        function: &str,
        sites: &BTreeSet<usize>,
        member: &str,
    ) -> bool {
        let mut taken = false;
        self.held.retain(|(site, key), held| {
            let found = sites.contains(site)
                && path_of(key) == member
                && held.state == ObjectState::OwnedMember;
            if found {
                state_read(function, &held.declaration, None, None);
                taken = true;
            }
            !found
        });
        taken
    }

    /// The states the constructor `declaration` states of the object at
    /// `site`, replacing what an earlier construction there left.
    pub(super) fn construct(
        &mut self,
        site: usize,
        declaration: &str,
        operands: &ConstructedOperands,
    ) {
        self.held
            .retain(|(at, key), _| *at != site || !operands.keys.contains(key));
        for (key, state) in &operands.states {
            self.held.insert(
                (site, key.clone()),
                Held {
                    state: state.clone(),
                    declaration: declaration.to_owned(),
                },
            );
        }
    }

    /// The join keeps a state only when every arriving path holds it.
    pub(super) fn join(&mut self, incoming: &Self) {
        self.held
            .retain(|key, held| incoming.held.get(key) == Some(held));
    }

    /// Whether no object has a state.
    pub(super) fn is_empty(&self) -> bool {
        self.held.is_empty()
    }

    /// Whether the object at `site` has a state: its presence, never what it
    /// is. A caller may only refuse on it.
    pub(super) fn mentions(&self, site: usize) -> bool {
        self.held.keys().any(|(held, _)| *held == site)
    }

    /// Drop the owned-member states of `sites` (rule 96: a call may rewrite
    /// the member).
    pub(super) fn spend_owned_members(&mut self, sites: &BTreeSet<usize>) {
        self.held.retain(|(site, _), held| {
            held.state != ObjectState::OwnedMember || !sites.contains(site)
        });
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_held_states.rs"]
mod tests;
