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

//! Card **FUNCTION-LINKER-CONTRACTS-WITHOUT-TARGET**: the contract
//! declarations a linked component is analysed with.
//!
//! A `[[quant #platform ...]]` declaration applies only under the targets its
//! scope admits, and only specialisation to a target puts one in force
//! (contract specification C06.2). Stage 1 specialises to the unit's target;
//! the link stage used the loaded contracts as they are, so a Windows
//! component read the default declaration. Here the component's target is the
//! one its units share, and a component with none, or with units of different
//! targets, is read under [`ResourceContracts::UNKNOWN_TARGET`]: no function
//! that has a platform declaration has a contract there, its default included.
//! `QCore.FragmentLinkStanding.componentTarget` and `declarationRead`.

use std::collections::BTreeMap;

use qcore_schemas::contract::ResourceContracts;

/// The one target every unit of a component states, if there is one.
pub fn component_target<'a>(targets: impl IntoIterator<Item = Option<&'a str>>) -> Option<&'a str> {
    let mut targets = targets.into_iter();
    let first = targets.next()??;
    targets.all(|target| target == Some(first)).then_some(first)
}

/// The run's contracts as each of its targets reads them.
pub struct TargetContracts<'a> {
    base: &'a ResourceContracts,
    /// Empty when no declaration states a platform scope: every target then
    /// reads the same contracts.
    by_target: BTreeMap<Option<String>, ResourceContracts>,
}

impl<'a> TargetContracts<'a> {
    pub fn new<'t>(
        base: &'a ResourceContracts,
        targets: impl IntoIterator<Item = Option<&'t str>>,
    ) -> Self {
        let mut by_target = BTreeMap::new();
        if !base.platform_functions().is_empty() {
            for target in targets.into_iter().chain([None]) {
                by_target
                    .entry(target.map(str::to_owned))
                    .or_insert_with(|| {
                        base.specialize_for_target(
                            target.unwrap_or(ResourceContracts::UNKNOWN_TARGET),
                        )
                    });
            }
        }
        Self { base, by_target }
    }

    /// The declarations in force for a component of `target`. A target this
    /// run did not state is read as an unknown one.
    #[must_use]
    pub fn of(&self, target: Option<&str>) -> &ResourceContracts {
        if self.by_target.is_empty() {
            return self.base;
        }
        self.by_target
            .get(&target.map(str::to_owned))
            .unwrap_or_else(|| &self.by_target[&None])
    }

    /// The loaded contracts, which the digests are taken over with the target.
    #[must_use]
    pub fn base(&self) -> &'a ResourceContracts {
        self.base
    }
}
