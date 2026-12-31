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

//! Gateway hook for card **AG1-FORMAL-ARRAY-ELEMENTS-RELEASED**: settles
//! [`FormalArrayElementReleases`] on a finished [`super::LegacyCfg`] using the
//! pure decision and reachability predicates in
//! [`crate::formal_array_element_release`].

use std::collections::{BTreeMap, BTreeSet};

use qcore_schemas::contract::{ResourceFunctionContract, ResourceParameterMode};

use crate::formal_array_element_release::{
    CountedLoopShape, FormalArrayElementReleases, Premises, admitted, null_guard_valid_in_loop,
    reachable_without_entering, release_enclosed_in_loop,
};
use crate::indexed_collection::IndexSpelling;

use super::{LegacyCfg, LegacyInstruction, Parser};

/// Populate `cfg.formal_array_element_releases` for every `ElementRelease`
/// (and optional guarding `BranchOnElementNull`) over an unrebound formal
/// pointer array whose static premises all hold.
pub(super) fn settle(cfg: &mut LegacyCfg, parser: &Parser<'_>) {
    let mut releases_by_base: BTreeMap<String, Vec<(usize, IndexSpelling)>> = BTreeMap::new();
    let mut stores_by_base: BTreeSet<String> = BTreeSet::new();
    let mut guards_by_base: BTreeMap<String, Vec<(usize, IndexSpelling, bool)>> = BTreeMap::new();
    let mut counted_headers: Vec<(usize, String)> = Vec::new();
    let mut counted_steps: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();

    for (id, node) in cfg.nodes.iter().enumerate() {
        match &node.instruction {
            LegacyInstruction::ElementRelease { base, index, .. } => {
                releases_by_base
                    .entry(base.clone())
                    .or_default()
                    .push((id, index.clone()));
            }
            LegacyInstruction::ElementStore { base, .. } => {
                stores_by_base.insert(base.clone());
            }
            LegacyInstruction::BranchOnElementNull {
                base,
                index,
                true_is_null,
                ..
            } => {
                guards_by_base.entry(base.clone()).or_default().push((
                    id,
                    index.clone(),
                    *true_is_null,
                ));
            }
            LegacyInstruction::CountedLoopHeader { index, .. } => {
                counted_headers.push((id, index.clone()));
            }
            LegacyInstruction::CountedLoopStep { index } => {
                counted_steps.entry(index.clone()).or_default().insert(id);
            }
            _ => {}
        }
    }

    if releases_by_base.is_empty() || counted_headers.is_empty() {
        return;
    }

    let adj: Vec<Vec<usize>> = cfg
        .nodes
        .iter()
        .map(|node| node.successors.clone())
        .collect();

    let mut result = FormalArrayElementReleases::default();

    for (base, releases) in &releases_by_base {
        let formal_pointer_array = parser.formal_parameters.contains(base)
            && parser.collection_types.pointer_element(base)
            && parser.frame_protected.contains(base)
            && !parser.descriptor_names.contains(base);

        let unique_release_for_base = releases.len() == 1 && !stores_by_base.contains(base);
        let Some((release_id, release_index)) = releases.first() else {
            continue;
        };

        let index_name = match release_index {
            IndexSpelling::Name(name) => Some(name.as_str()),
            IndexSpelling::Literal(_) | IndexSpelling::PostIncrement(_) => None,
        };
        let index_is_counter_name = index_name.is_some();

        let formal_unrebound_and_unreleased = cfg
            .nodes
            .iter()
            .all(|node| !instruction_rebinds_aliases_or_releases(&node.instruction, base));

        // Find the unique enclosing top-level counted loop for `(release_id, index_name)`.
        let matching_loop = index_name.and_then(|idx_name| {
            let steps = counted_steps.get(idx_name)?;
            let mut found: Option<CountedLoopShape> = None;
            for &(header_id, ref header_idx) in &counted_headers {
                if header_idx != idx_name {
                    continue;
                }
                let Some(&body_start) = adj[header_id].first() else {
                    continue;
                };
                let Some(&exit_start) = adj[header_id].get(1) else {
                    continue;
                };
                // Collect every step node for `idx_name` reachable from
                // `body_start` without crossing `header_id`.
                let body_nodes =
                    reachable_without_entering(&adj, body_start, &BTreeSet::from([header_id]));
                let mut boundary = BTreeSet::from([header_id]);
                for &step_id in steps {
                    if body_nodes.contains(&step_id) {
                        boundary.insert(step_id);
                    }
                }
                let shape = CountedLoopShape {
                    header: header_id,
                    body_start,
                    exit_start,
                    boundary,
                };
                if release_enclosed_in_loop(&adj, cfg.entry, *release_id, &shape) {
                    if found.is_some() {
                        // Ambiguous: more than one enclosing counted loop.
                        return None;
                    }
                    found = Some(shape);
                }
            }
            found
        });

        let enclosed_in_single_counted_loop = matching_loop.is_some();

        // Check optional BranchOnElementNull guards for `base`.
        let guards = guards_by_base.get(base).map(Vec::as_slice).unwrap_or(&[]);
        let (null_guard_valid, admitted_guard_id) = match (guards, &matching_loop, index_name) {
            ([], _, _) => (true, None),
            (
                [(guard_id, IndexSpelling::Name(name), true_is_null)],
                Some(loop_shape),
                Some(idx_name),
            ) if name == idx_name => {
                let null_edge = usize::from(!*true_is_null);
                let valid = adj[*guard_id]
                    .get(null_edge)
                    .copied()
                    .is_some_and(|null_succ| {
                        null_guard_valid_in_loop(
                            &adj,
                            cfg.entry,
                            *release_id,
                            *guard_id,
                            null_succ,
                            loop_shape,
                        )
                    });
                (valid, valid.then_some(*guard_id))
            }
            _ => (false, None),
        };

        let premises = Premises {
            formal_pointer_array,
            index_is_counter_name,
            formal_unrebound_and_unreleased,
            unique_release_for_base,
            enclosed_in_single_counted_loop,
            null_guard_valid,
        };

        if admitted(premises) {
            result.release_nodes.insert(*release_id);
            cfg.nodes[*release_id].source_reads.clear();
            cfg.nodes[*release_id].source_releases.clear();
            if let Some(guard_id) = admitted_guard_id {
                result.null_branch_nodes.insert(guard_id);
                cfg.nodes[guard_id].source_reads.clear();
            }
        }
    }

    cfg.formal_array_element_releases = result;
}

/// Whether `instruction` writes, rebinds, aliases/copies, escapes, or
/// releases/consumes `base`. Exhaustive over `LegacyInstruction` so any new
/// variant must be classified explicitly.
fn instruction_rebinds_aliases_or_releases(instruction: &LegacyInstruction, base: &str) -> bool {
    match instruction {
        LegacyInstruction::Acquire { destination, .. }
        | LegacyInstruction::Clear { destination }
        | LegacyInstruction::OpaqueValue { destination, .. }
        | LegacyInstruction::VaArgPointer { destination }
        | LegacyInstruction::ForgetScalar { destination } => destination == base,

        LegacyInstruction::MoveOut {
            destination,
            base: move_base,
            ..
        } => destination == base || move_base == base,

        LegacyInstruction::InteriorMoveOut {
            destination,
            container,
            ..
        } => destination == base || container == base,

        LegacyInstruction::Alias {
            destination,
            source,
        }
        | LegacyInstruction::PointerStep {
            destination,
            source,
            ..
        } => destination == base || source == base,

        LegacyInstruction::Release { source }
        | LegacyInstruction::Escape { source }
        | LegacyInstruction::EscapeIfOwned { source }
        | LegacyInstruction::ExactFormalReturn { source, .. } => source == base,

        LegacyInstruction::DerivedMemberReturn { base: ret_base, .. }
        | LegacyInstruction::SelfInitCall { base: ret_base, .. }
        | LegacyInstruction::TrackedSelfInit { base: ret_base, .. }
        | LegacyInstruction::ScalarMemberStore { base: ret_base, .. } => ret_base == base,

        LegacyInstruction::SubObjectStore { destination, .. } => {
            destination.base.as_deref() == Some(base) || destination.place == base
        }

        LegacyInstruction::PointerStore { store, .. } => store.root == base,

        LegacyInstruction::AggregateStore { place } => {
            place == base
                || crate::aggregate_store::place_owner(place).is_some_and(|owner| owner == base)
        }

        LegacyInstruction::OffsetReturn { bases, .. } => bases.iter().any(|name| name == base),

        LegacyInstruction::CallbackFormalCall {
            formal,
            destination,
            argument_names,
            ..
        } => {
            formal == base
                || destination.as_deref() == Some(base)
                || argument_names.iter().any(|name| name == base)
        }

        LegacyInstruction::ContractCall {
            destination,
            arguments,
            contract,
            nested,
            ..
        } => {
            destination.as_deref() == Some(base)
                || call_modifies_or_releases(arguments, contract, base)
                || nested
                    .iter()
                    .any(|call| call_modifies_or_releases(&call.arguments, &call.contract, base))
        }

        LegacyInstruction::ElementStore {
            base: store_base,
            call,
            source,
            ..
        } => {
            store_base == base
                || source.as_deref() == Some(base)
                || call
                    .as_deref()
                    .is_some_and(|inner| instruction_rebinds_aliases_or_releases(inner, base))
        }

        LegacyInstruction::BranchOnNull { .. }
        | LegacyInstruction::BranchOnValidity { .. }
        | LegacyInstruction::BranchOnResult { .. }
        | LegacyInstruction::BranchOnDistinct { .. }
        | LegacyInstruction::BranchOnElementNull { .. }
        | LegacyInstruction::CountedLoopHeader { .. }
        | LegacyInstruction::CountedLoopStep { .. }
        | LegacyInstruction::CountedLoopEntry { .. }
        | LegacyInstruction::DecrementLoopHeader { .. }
        | LegacyInstruction::ElementRelease { .. }
        | LegacyInstruction::IndirectScalarAccess { .. }
        | LegacyInstruction::ArgumentReads { .. }
        | LegacyInstruction::CellProtocolStep { .. }
        | LegacyInstruction::NoOp
        | LegacyInstruction::Unknown { .. } => false,
    }
}

fn call_modifies_or_releases(
    arguments: &[Option<String>],
    contract: &ResourceFunctionContract,
    base: &str,
) -> bool {
    arguments.iter().enumerate().any(|(index, argument)| {
        if argument.as_deref() != Some(base) {
            return false;
        }
        !matches!(
            contract.parameters.get(index),
            Some(ResourceParameterMode::Borrowed)
        )
    })
}
