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

//! Card **CB-2** (gateway rule 11qc): the route-G adapter of
//! [`crate::correlated_guard`].
//!
//! * [`read`] is the parser half: the conjuncts of one `if` condition (G1,
//!   G2), carried on the statement as a [`GuardSpan`].
//! * [`settle`] pairs the outermost block's guarded `if`s after the CFG is
//!   built (G3, G4, G5) and records `second -> first` branch nodes in
//!   [`LegacyCfg::correlated_guards`].
//! * [`prunes`] decides G6 on the finished CFG of one analysis: the sites
//!   each recorded second test's false edge drops.
//! * [`refine`] drops them on that edge, only where the state mentions the
//!   site in its resource, pointer and nullable maps alone; anywhere else the
//!   edge keeps its state.

use std::collections::{BTreeMap, BTreeSet};

use crate::correlated_guard::{self as rule, Atom};

use super::condition_desugar::ConditionPlan;
use super::{
    AbstractState, CorrelatedGuardDecider, LegacyCfg, LegacyInstruction, LegacyNodeId, Statement,
    Token, may_write_names,
};

/// The parser's reading of one `if` condition that G1 and G2 admit.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GuardSpan {
    /// The index of the `if` token in the unit's token stream (unique).
    pub(super) key: usize,
    /// The index of the condition's closing parenthesis.
    pub(super) condition_end: usize,
    pub(super) conjuncts: Vec<Atom>,
}

/// Parser half: `Some` when the condition is a pure conjunction over
/// frame-protected names.
pub(super) fn read(
    condition: &[Token],
    key: usize,
    condition_end: usize,
    protected: &BTreeSet<String>,
) -> Option<Box<GuardSpan>> {
    let texts = condition
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    let conjuncts = rule::read_conjuncts(&texts, protected).ok()?;
    Some(Box::new(GuardSpan {
        key,
        condition_end,
        conjuncts,
    }))
}

/// Where a guarded `if` stands in the CFG (card CB-2; cards
/// CB2-PLANNED-GUARD-NODES and CB2-PLANNED-NEGATED-DECIDER for a desugared
/// condition).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct GuardNode {
    /// As the first test: the node and successor edge index (`0` or `1`)
    /// taken exactly when the condition holds.
    pub(super) decider: CorrelatedGuardDecider,
    /// As the second test: the nodes whose edge 1 ([`FALSE_EDGE`]) is taken
    /// only when the condition fails.
    pub(super) false_edges: Vec<LegacyNodeId>,
}

impl GuardNode {
    /// An `if` lowered to one two-way branch node.
    pub(super) fn branch(node: LegacyNodeId) -> Self {
        Self {
            decider: CorrelatedGuardDecider { node, true_edge: 0 },
            false_edges: vec![node],
        }
    }
}

/// Cards **CB2-PLANNED-GUARD-NODES** and **CB2-PLANNED-NEGATED-DECIDER**
/// (rule 11qc amended): an `if` whose condition was lowered through `plan`,
/// its nodes pushed from `first`, as a guard ([`rule::planned_guard`]);
/// `None` declines the `if` as a guard.
pub(super) fn planned_guard(plan: &ConditionPlan, first: LegacyNodeId) -> Option<GuardNode> {
    use super::condition_desugar::Target;
    let shape = plan
        .nodes
        .iter()
        .map(|node| {
            let decides = matches!(
                node.instruction,
                LegacyInstruction::BranchOnNull { .. } | LegacyInstruction::NoOp
            );
            let successors = node
                .successors
                .iter()
                .map(|target| match target {
                    Target::True => rule::PlanEdge::True,
                    Target::False => rule::PlanEdge::False,
                    Target::Node(index) => rule::PlanEdge::Node(*index),
                })
                .collect();
            (decides, successors)
        })
        .collect::<Vec<_>>();
    let guard = rule::planned_guard(&shape)?;
    Some(GuardNode {
        decider: CorrelatedGuardDecider {
            node: first + guard.decider,
            true_edge: guard.decider_true_edge,
        },
        false_edges: guard.false_edges.iter().map(|node| first + node).collect(),
    })
}

/// G3–G5 over the outermost block: record `second -> first` for every
/// ordered pair of guarded top-level `if`s whose branch node the builder
/// recorded (`guard_nodes`, keyed by [`GuardSpan::key`]).
///
/// `volatile` answers whether a name may be `volatile`-qualified; `None`
/// declines every pair (the unit spells `volatile` and Clang's facts are
/// unavailable).
pub(super) fn settle(
    cfg: &mut LegacyCfg,
    statements: &[Statement],
    guard_nodes: &BTreeMap<usize, GuardNode>,
    tokens: &[Token],
    function: &str,
    body_start: usize,
    volatile: Option<&dyn Fn(&str) -> bool>,
) {
    let Some(volatile) = volatile else {
        return;
    };
    let Some(body_end) = super::matching(tokens, body_start, "{", "}") else {
        return;
    };
    // The declarator and the body: the last `NAME (` before the body.
    let Some(declarator) = (0..body_start).rev().find(|&at| {
        tokens[at].text == function && tokens.get(at + 1).is_some_and(|next| next.text == "(")
    }) else {
        return;
    };
    let whole = tokens[declarator..=body_end]
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    if !rule::body_admits(&whole) {
        return;
    }
    let guarded = statements
        .iter()
        .filter_map(|statement| match statement.unlocated() {
            Statement::If {
                correlation: Some(span),
                ..
            } => guard_nodes.get(&span.key).map(|node| (span.as_ref(), node)),
            _ => None,
        })
        .collect::<Vec<_>>();
    for (index, (second, second_nodes)) in guarded.iter().enumerate() {
        let operands = rule::operands(&second.conjuncts);
        if operands.iter().any(|name| volatile(name)) {
            continue;
        }
        // The nearest earlier test that entails this one and whose span no
        // operand is written in.
        let first = guarded[..index].iter().rev().find(|(first, _)| {
            rule::entails(&first.conjuncts, &second.conjuncts) && {
                let range = tokens[first.key..=second.condition_end]
                    .iter()
                    .map(|token| token.text.as_str())
                    .collect::<Vec<_>>();
                may_write_names(&range).is_disjoint(&operands)
            }
        });
        // Card CB2-PLANNED-GUARD-NODES: a desugared second test is refined
        // on every edge that leaves it false, each paired with the first's
        // deciding node.
        if let Some((_, first_nodes)) = first {
            for &second_node in &second_nodes.false_edges {
                cfg.correlated_guards
                    .insert(second_node, first_nodes.decider);
            }
        }
    }
}

/// G6 on the finished CFG: each recorded second test's prunable sites.
pub(super) fn prunes(
    cfg: &LegacyCfg,
    excluded: &BTreeSet<usize>,
) -> BTreeMap<LegacyNodeId, BTreeSet<usize>> {
    if cfg.correlated_guards.is_empty() {
        return BTreeMap::new();
    }
    let successors = cfg
        .nodes
        .iter()
        .map(|node| node.successors.clone())
        .collect::<Vec<_>>();
    let produced = cfg
        .nodes
        .iter()
        .map(|node| super::instruction_produced_sites(&node.instruction))
        .collect::<Vec<_>>();
    cfg.correlated_guards
        .iter()
        .filter_map(|(&second, &first)| {
            let sites = rule::prunable_sites(
                &successors,
                &produced,
                cfg.entry,
                first.node,
                first.true_edge,
                second,
                excluded,
            )?;
            (!sites.is_empty()).then_some((second, sites))
        })
        .collect()
}

/// The false edge of a recorded second test.
pub(super) const FALSE_EDGE: usize = 1;

/// Drop `prunes[node]`'s sites from the false edge's state, each only where
/// [`plain`] holds; a site that fails it keeps the edge's state unchanged
/// for that site.
pub(super) fn refine(
    node: LegacyNodeId,
    edge: usize,
    state: &mut AbstractState,
    prunes: &BTreeMap<LegacyNodeId, BTreeSet<usize>>,
) {
    if edge != FALSE_EDGE {
        return;
    }
    let Some(sites) = prunes.get(&node) else {
        return;
    };
    for &site in sites {
        if plain(state, site) {
            drop_site(state, site);
        }
    }
}

/// Whether `site` appears in `state` only in its resource status, pointer
/// targets and nullable marks, and dropping it leaves every pointer bound
/// (possibly null or unknown). Every map that relates a site to anything
/// else must not mention it, and the maps whose keys are not sites must be
/// empty.
pub(super) fn plain(state: &AbstractState, site: usize) -> bool {
    let mentions_set = |set: &BTreeSet<usize>| set.contains(&site);
    let mentions_map = |map: &BTreeMap<usize, BTreeSet<usize>>| {
        map.iter().any(|(k, v)| *k == site || v.contains(&site))
    };
    let mentions_links = |links: &BTreeMap<usize, BTreeMap<String, BTreeSet<usize>>>| {
        links.iter().any(|(owner, fields)| {
            *owner == site || fields.values().any(|children| children.contains(&site))
        })
    };
    let pointers_survive = state.pointers.values().all(|pointer| {
        !pointer.targets.contains(&site)
            || pointer.targets.len() > 1
            || pointer.unknown
            || pointer.may_be_null
    });
    pointers_survive
        && !mentions_map(&state.conditional_replacements)
        && !mentions_map(&state.contained)
        && !mentions_links(&state.field_links)
        && !mentions_links(&state.partial_links)
        && !mentions_links(&state.conditional_links)
        && !state
            .lookup_links
            .iter()
            .any(|((owner, _, _), child)| *owner == site || *child == Some(site))
        && !mentions_set(&state.unresolved_effect_sites)
        && !mentions_set(&state.refused_release_sites)
        && !mentions_set(&state.directly_released_unresolved_sites)
        && !state
            .collections
            .contains_key(&crate::indexed_collection::CollectionOwner::HeapSite(site))
        && !mentions_set(&state.published)
        && !state.published_members.contains_key(&site)
        && !mentions_set(&state.published_may)
        && !state.forget_marked.contains_key(&site)
        && !state
            .status_witnesses
            .values()
            .any(|(held, _)| *held == site)
        && !state.references.contains_key(&site)
        && !state.constructed.mentions(site)
        && !mentions_set(&state.member_path_taken)
        && !mentions_set(&state.unlinked)
        && !state.link_ready.iter().any(|(held, _)| *held == site)
        && !state.carried_links.contains_key(&site)
        && !state.owned_unless.contains_key(&site)
        && !state
            .released_bindings
            .iter()
            .any(|(_, held)| *held == site)
        && !state.escaped_bindings.iter().any(|(_, held)| *held == site)
        && state.retained.is_empty()
        && state.poisoned.is_empty()
        && state.forwarded_lifetimes.is_empty()
        && state.registries.is_empty()
        && state.registry_retained_frame.is_empty()
        && state.interior_limited.is_empty()
        && state.member_slot_states.is_empty()
        && state.pending_ptr_handoffs.is_empty()
        && state.pending_callback_return_outs.is_empty()
        && state.pending_conditional_releases.is_empty()
        && state.multi_parent_borrows.is_empty()
        && state.event_registrations.is_empty()
        && state.cells == Default::default()
        && state.cell_witnesses.is_empty()
        && state.derived_out_witnesses.is_empty()
        && state.cell_protocols.is_empty()
        && state.invalidated.is_empty()
        && state.borrows.is_empty()
}

/// Remove `site` from the resource, nullable and pointer maps. A binding
/// left with no target is the null constant's binding (`Clear`) when it was
/// possibly null and not unknown, and otherwise keeps its flags.
pub(super) fn drop_site(state: &mut AbstractState, site: usize) {
    state.resources.remove(&site);
    state.nullable_sites.remove(&site);
    for pointer in state.pointers.values_mut() {
        if pointer.targets.remove(&site) && pointer.targets.is_empty() && !pointer.unknown {
            pointer.derivation = Default::default();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::CorrelatedGuardDecider;

    #[test]
    fn decider_serde_preserves_plain_edge_0_and_roundtrips_edge_1() {
        let plain = CorrelatedGuardDecider {
            node: 7,
            true_edge: 0,
        };
        let plain_json = serde_json::to_string(&plain).expect("serialize edge 0");
        assert_eq!(plain_json, "7");
        let decoded_plain: CorrelatedGuardDecider =
            serde_json::from_str(&plain_json).expect("deserialize edge 0");
        assert_eq!(decoded_plain, plain);

        let negated = CorrelatedGuardDecider {
            node: 7,
            true_edge: 1,
        };
        let negated_json = serde_json::to_string(&negated).expect("serialize edge 1");
        assert_eq!(negated_json, r#"{"node":7,"true_edge":1}"#);
        let decoded_negated: CorrelatedGuardDecider =
            serde_json::from_str(&negated_json).expect("deserialize edge 1");
        assert_eq!(decoded_negated, negated);
    }
}
