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

//! Card **FQ-53** (follow-up LEGACY-CFG-NODE-FIXTURES-SPELL-EVERY-FIELD): the
//! one home of the hand-built [`LegacyCfgNode`] and [`LegacyCfg`] fixtures.
//!
//! A unit test that builds a node or a CFG by hand starts from one of these
//! and overrides the fields it measures with struct-update syntax, so a field
//! added to either type is spelled here and nowhere else in the unit tests.
//!
//! **Test-only by construction.** The module is compiled under `#[cfg(test)]`
//! only, so no production path can reach a defaulted fact through it: every
//! production node and CFG keeps spelling each field at its construction site
//! (`legacy_cfg_builder.rs`, `legacy_recursion.rs`, ...). Neither type derives
//! `Default`.

use super::{LegacyCfg, LegacyCfgNode, LegacyInstruction, LegacyNodeId};

impl LegacyCfgNode {
    /// A node with `instruction`, `successors`, `line` and `is_exit`, and no
    /// other fact: no retained lookup frame or read, and no loop exit edge.
    pub(crate) fn fixture(
        instruction: LegacyInstruction,
        successors: Vec<LegacyNodeId>,
        line: usize,
        is_exit: bool,
    ) -> Self {
        Self {
            lookup: None,
            lookup_read: None,
            source_reads: Vec::new(),
            source_releases: Vec::new(),
            instruction,
            successors,
            line,
            source_offset: None,
            is_exit,
            loop_exit_edge: None,
        }
    }
}

impl LegacyCfg {
    /// The CFG of `function` over `nodes`, entered at `entry`, with every
    /// source-derived fact empty.
    pub(crate) fn fixture(function: &str, entry: LegacyNodeId, nodes: Vec<LegacyCfgNode>) -> Self {
        Self {
            function: function.to_owned(),
            entry,
            nodes,
            publications: Default::default(),
            conditional_names: Default::default(),
            tie_names: Default::default(),
            traversal: Default::default(),
            cell_tests: Default::default(),
            cell_frames: Default::default(),
            unread_cell_writes: Default::default(),
            new_record_guards: Default::default(),
            thread_local_reads: Default::default(),
            owned_unless: Default::default(),
            bound_untracked_roots: Default::default(),
            correlated_guards: Default::default(),
            untracked_member_stores: Default::default(),
            helper_adoptions: Default::default(),
            scalar_observations: Default::default(),
            pass_guarded_sites: Default::default(),
            nonzero_scalar_writes: Default::default(),
            scalar_eq_one_branches: Default::default(),
            value_guard_branches: Default::default(),
            formal_array_element_releases: Default::default(),
            automatic_collection_arrays: Default::default(),
        }
    }
}
