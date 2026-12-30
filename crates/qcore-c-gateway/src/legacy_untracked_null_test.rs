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

//! Card **CG10-BOUND-ROOT-NULLABLE-OR-TRACKED** (gateway rule 77a): the
//! parser's and the transfer's adapter for [`crate::untracked_null_test`].
//!
//! Eligibility is settled once per function, only for the locals a null test
//! names, so a function with none asks Clang for nothing more. The facts are
//! read off the state entering the test; [`super::borrowed_path_local_route`]
//! consults [`decides`] where rule 77 did not answer.

use std::collections::BTreeSet;

use serde_json::json;

use super::{AbstractState, LegacyCfg, LegacyInstruction, Parser};
use crate::bound_untracked::rooted_at;
use crate::typed_access_path::{parity_enabled, record_row};
use crate::untracked_null_test::{
    Decision, Facts, ReturnDecision, ReturnFacts, decide, decide_return,
};

impl Parser<'_> {
    /// The automatic pointer locals a null test or `return` of `cfg` names
    /// that rule 11d calls eligible roots (one automatic declaration of
    /// pointer type, no foreign reference, no `&`); a formal is never one.
    pub(super) fn null_tested_locals(
        &self,
        cfg: &LegacyCfg,
        scalars: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        let tested: BTreeSet<&String> = cfg
            .nodes
            .iter()
            .filter_map(|node| match &node.instruction {
                LegacyInstruction::BranchOnNull { source, .. }
                | LegacyInstruction::EscapeIfOwned { source } => Some(source),
                _ => None,
            })
            .filter(|name| !scalars.contains(*name) && !self.formal_parameters.contains(*name))
            .collect();
        if tested.is_empty() {
            return BTreeSet::new();
        }
        let Some(index) = self.typed_positions_index() else {
            return BTreeSet::new();
        };
        tested
            .into_iter()
            .filter(|name| {
                crate::bound_untracked_store_address::eligible_root_by_name(&index.function, name)
            })
            .cloned()
            .collect()
    }

    /// Card CG10-UNTRACKED-ALIAS-RETURN: the `eligible` locals a `return` of
    /// `cfg` names that hold only loads
    /// ([`crate::borrowed_path_local::loads_only`]).
    pub(super) fn loaded_returns(
        &self,
        cfg: &LegacyCfg,
        eligible: &BTreeSet<String>,
    ) -> BTreeSet<String> {
        let returned: BTreeSet<&String> = cfg
            .nodes
            .iter()
            .filter_map(|node| match &node.instruction {
                LegacyInstruction::EscapeIfOwned { source } if eligible.contains(source) => {
                    Some(source)
                }
                _ => None,
            })
            .collect();
        if returned.is_empty() {
            return BTreeSet::new();
        }
        let Some(index) = self.typed_positions_index() else {
            return BTreeSet::new();
        };
        let loaded = crate::borrowed_path_local::loads_only(&index.function);
        returned
            .into_iter()
            .filter(|name| loaded.contains(*name))
            .cloned()
            .collect()
    }
}

/// Whether some path reaching `state` tracks custody anywhere: a resource
/// site of any status, a frame container's interior member, a retention, a
/// callback registration, a declared borrow or a value a borrow's end
/// invalidated.
fn tracks(state: &AbstractState) -> bool {
    !(state.resources.is_empty()
        && state.interior_limited.is_empty()
        && state.moved_out_dest.is_empty()
        && state.unresolved_interior.is_empty()
        && state.registry_retained_frame.is_empty()
        && state.registries.is_empty()
        && state.retained.is_empty()
        && state.borrows.is_empty()
        && state.invalidated.is_empty())
}

/// The facts of a null test of `name` in `state`.
fn facts(state: &AbstractState, name: &str, eligible: &BTreeSet<String>) -> Facts {
    Facts {
        eligible: eligible.contains(name),
        target_free: !state.widened
            && state.pointers.get(name).is_some_and(|pointer| {
                pointer.targets.is_empty() && pointer.unknown && pointer.derivation.is_identity()
            }),
        rooted: state.pointers.keys().any(|place| rooted_at(place, name)),
        path_refused: state.unmodeled,
        tracks: tracks(state),
    }
}

/// Whether a null test of `name` entered in `state` is decided under rule 77a.
pub(super) fn decides(state: &AbstractState, name: &str, eligible: &BTreeSet<String>) -> bool {
    decide(facts(state, name, eligible)) == Decision::Decided
}

/// Card **CG10-UNTRACKED-ALIAS-RETURN**: whether `return name;` entered in
/// `state` escapes nothing: rule 77a's conditions, a local holding only loads,
/// and a function without an owned-return custody contract.
pub(super) fn return_decides(
    state: &AbstractState,
    name: &str,
    names: &super::TraversalNames,
    owned_return_contract: bool,
) -> bool {
    decide_return(ReturnFacts {
        base: facts(state, name, &names.null_tested),
        loaded: names.loaded_returns.contains(name),
        owned_return_contract,
    }) == ReturnDecision::Decided
}

/// Parity only: one row per settled null test of an unknown binding, with the
/// decision. It decides nothing.
pub(super) fn record_census(cfg: &LegacyCfg, incoming: &[Option<AbstractState>]) {
    if !parity_enabled() {
        return;
    }
    for (node_id, node) in cfg.nodes.iter().enumerate() {
        let (LegacyInstruction::BranchOnNull { source, .. }, Some(state)) =
            (&node.instruction, incoming[node_id].as_ref())
        else {
            continue;
        };
        if !state
            .pointers
            .get(source)
            .is_some_and(|pointer| pointer.unknown && pointer.derivation.is_identity())
        {
            continue;
        }
        let answer = decide(facts(state, source, &cfg.traversal.null_tested));
        let older = cfg.traversal.borrowed_path.contains(source);
        record_row(json!({
            "function": cfg.function,
            "line": node.line,
            "texts": [],
            "position": "untracked-null-test",
            "root": source,
            "decision": answer.code(),
            "rule77": older,
            "old_route": "flow",
            "old_admitted": older,
            "new_admitted": older || answer == Decision::Decided,
            "disagreement": !older && answer == Decision::Decided,
        }));
    }
}
