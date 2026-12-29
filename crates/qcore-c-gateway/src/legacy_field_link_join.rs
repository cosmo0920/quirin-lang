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

//! Card **B08-FIELD-LINK-JOIN-SILENT-UNRESOLVED** (gateway rule 11c): the
//! route-G adapter of [`crate::field_link_join`], called from thin hooks in
//! `legacy_c.rs` and `legacy_loop_generations.rs`.
//!
//! * [`join`] is the B08 field-link join. It keeps the union of the links
//!   and records in `partial_links` every `(owner, field, child)` that does
//!   not hold on both sides. It adds **no** unresolved effect: the child's
//!   obligation stays exactly what the two paths' statuses say, so an
//!   owner's release (which does not cascade, P-B08-SHALLOW) leaves a
//!   possibly-live child to be reported at the exit as in the straight-line
//!   form. [`stored`], [`prune`] and [`rename`] keep `partial_links` a subset
//!   of `field_links` through a store, every other transfer and a
//!   generation shift.
//! * [`escape_cascade`] is the escape of an owner through its field links:
//!   [`crate::field_link_join::escape_step`] for each child it reaches. A
//!   refused child keeps its status with an unresolved effect, and
//!   [`report_escape_refusal`] reports the refusal at the escape.
//! * [`partial_field`] tells a read through a member that its link may not
//!   hold on every path, so the read refuses.
//! * [`exit_backstop`] is the floor under every rule: a settled exit on a
//!   path no refusal reached that still withholds a possibly-live identity
//!   with an unresolved effect reports a refusal
//!   ([`crate::field_link_join::exit_refuses`]).
//! * [`record_escape_exposure`] is the card's census (parity only, it decides
//!   nothing): each child an escape reaches that may be live and is not
//!   carried on every path, or has a mixed status (`position:
//!   "field-link-escape"`).

use std::collections::{BTreeMap, BTreeSet};

use serde_json::json;

use super::{
    AbstractPointer, AbstractState, CONTAINED, ESCAPED, LIVE, LegacyCfg, LegacyDiagnostic,
    LegacyDiagnosticKind, LegacyNodeId, Statement, Token, correlated_guard_route,
    mark_unresolved_effect, may_write_names,
};
use crate::field_link_join::{EscapeStep, exit_refuses};
use crate::one_arm_link_join::{
    CondLink, SideState, compose_path_link, escape_step_cond, join_cond_link, merge_reached_link,
};
use crate::typed_access_path::{parity_enabled, record_row};

/// The refusal an escape reports for a linked child that may be live on a
/// path the escape does not carry it, or whose status is mixed.
pub(crate) const ESCAPE_REFUSED: &str =
    "field-link escape: a linked child may still be live on a path the escape does not carry it";
/// The refusal a settled exit reports when it withholds a possibly-live
/// identity with an unresolved effect on a path no refusal reached.
pub(crate) const EXIT_WITHHELD: &str =
    "exit withholds a possibly-live obligation whose effect is unresolved and unreported";

type Links = BTreeMap<usize, BTreeMap<String, BTreeSet<usize>>>;

/// Card **W44-CALL-RESULT-ONE-ARM-LINK**: record every `if` branch node whose
/// condition is a pure conjunction over frame-protected, non-volatile operands
/// never written from the `if` to the end of the body.
pub(super) fn settle_stable_branches(
    cfg: &mut LegacyCfg,
    statements: &[Statement],
    guard_nodes: &BTreeMap<usize, correlated_guard_route::GuardNode>,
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
    let Some(declarator) = (0..body_start).rev().find(|&at| {
        tokens[at].text == function && tokens.get(at + 1).is_some_and(|next| next.text == "(")
    }) else {
        return;
    };
    let whole = tokens[declarator..=body_end]
        .iter()
        .map(|token| token.text.as_str())
        .collect::<Vec<_>>();
    if !crate::correlated_guard::body_admits(&whole) {
        return;
    }
    let mut guarded = Vec::new();
    collect_guarded_ifs(statements, guard_nodes, &mut guarded);
    for (span, guard_node) in guarded {
        let operands = crate::correlated_guard::operands(&span.conjuncts);
        if operands.is_empty() || operands.iter().any(|name| volatile(name)) {
            continue;
        }
        let tail = tokens[span.key..=body_end]
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        if may_write_names(&tail).is_disjoint(&operands) {
            cfg.stable_branch_nodes.insert(guard_node.decider);
            cfg.stable_branch_nodes
                .extend(guard_node.false_edges.iter().copied());
        }
    }
}

fn collect_guarded_ifs<'a>(
    statements: &'a [Statement],
    guard_nodes: &'a BTreeMap<usize, correlated_guard_route::GuardNode>,
    out: &mut Vec<(
        &'a correlated_guard_route::GuardSpan,
        &'a correlated_guard_route::GuardNode,
    )>,
) {
    for statement in statements {
        match statement.unlocated() {
            Statement::Block(inner) => collect_guarded_ifs(inner, guard_nodes, out),
            Statement::If {
                correlation,
                then_body,
                else_body,
                ..
            } => {
                if let Some(span) = correlation
                    && let Some(node) = guard_nodes.get(&span.key)
                {
                    out.push((span.as_ref(), node));
                }
                collect_guarded_ifs(then_body, guard_nodes, out);
                collect_guarded_ifs(else_body, guard_nodes, out);
            }
            _ => {}
        }
    }
}

/// Card **W44-CALL-RESULT-ONE-ARM-LINK**: precompute, for each join node of
/// `cfg`, the non-caller produced sites stably guarded up to that join.
pub(super) fn stably_guarded(
    cfg: &LegacyCfg,
    excluded: &BTreeSet<usize>,
) -> BTreeMap<LegacyNodeId, BTreeSet<usize>> {
    if cfg.stable_branch_nodes.is_empty() {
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
    crate::one_arm_link_join::stably_guarded_sites(
        &successors,
        &produced,
        cfg.entry,
        &cfg.stable_branch_nodes,
        excluded,
    )
}

/// Whether `owner->field` is provably null in `state`: either explicitly
/// cleared to `NULL`, or allocated by a declared zeroing allocator and never
/// dirtied.
fn field_known_null(state: &AbstractState, owner: usize, field: &str) -> bool {
    state
        .explicit_null_fields
        .get(&owner)
        .is_some_and(|fields| fields.contains(field))
        || (state.zero_initialized_sites.contains(&owner)
            && !state
                .dirty_zero_fields
                .get(&owner)
                .is_some_and(|fields| fields.contains(field)))
}

fn side_cond_link(
    links: &BTreeSet<usize>,
    partial: &Links,
    conditional: &Links,
    owner: usize,
    field: &str,
    child: usize,
) -> CondLink {
    if !links.contains(&child) {
        CondLink::Absent
    } else if conditional
        .get(&owner)
        .and_then(|fields| fields.get(field))
        .is_some_and(|children| children.contains(&child))
    {
        CondLink::Conditional
    } else if partial
        .get(&owner)
        .and_then(|fields| fields.get(field))
        .is_some_and(|children| children.contains(&child))
    {
        CondLink::Partial
    } else {
        CondLink::Must
    }
}

/// The B08 field-link join of `incoming` into `state` (no conditional
/// one-arm promotion; used by unit tests and fallback paths).
#[cfg_attr(not(test), allow(dead_code))]
pub(super) fn join(state: &mut AbstractState, incoming: &AbstractState) {
    let before = state.clone();
    join_with(state, &before, incoming, &BTreeSet::new());
}

/// The B08 + W44-CALL-RESULT-ONE-ARM-LINK field-link join of `incoming` into
/// `state`, reading the pre-join left state `before` and the join point's
/// `stably_guarded` sites.
pub(super) fn join_with(
    state: &mut AbstractState,
    before: &AbstractState,
    incoming: &AbstractState,
    stably_guarded: &BTreeSet<usize>,
) {
    let owners = before
        .field_links
        .keys()
        .chain(incoming.field_links.keys())
        .copied()
        .collect::<BTreeSet<_>>();
    let mut partial = Links::new();
    let mut conditional = Links::new();
    for owner in owners {
        let mine = before.field_links.get(&owner).cloned().unwrap_or_default();
        let theirs = incoming
            .field_links
            .get(&owner)
            .cloned()
            .unwrap_or_default();
        let fields = mine
            .keys()
            .chain(theirs.keys())
            .cloned()
            .collect::<BTreeSet<_>>();
        let mut joined: BTreeMap<String, BTreeSet<usize>> = BTreeMap::new();
        for field in fields {
            let left = mine.get(&field).cloned().unwrap_or_default();
            let right = theirs.get(&field).cloned().unwrap_or_default();
            let union = left.union(&right).copied().collect::<BTreeSet<_>>();
            if union.is_empty() {
                continue;
            }
            let left_null = field_known_null(before, owner, &field);
            let right_null = field_known_null(incoming, owner, &field);
            let mut one_sided = BTreeSet::new();
            let mut cond_children = BTreeSet::new();
            for &child in &union {
                let left_status = before.resources.get(&child).copied();
                let right_status = incoming.resources.get(&child).copied();
                let left_side = SideState {
                    link: side_cond_link(
                        &left,
                        &before.partial_links,
                        &before.conditional_links,
                        owner,
                        &field,
                        child,
                    ),
                    child_exactly_live: left_status == Some(LIVE),
                    child_absent: left_status.is_none(),
                    field_null: left_null,
                };
                let right_side = SideState {
                    link: side_cond_link(
                        &right,
                        &incoming.partial_links,
                        &incoming.conditional_links,
                        owner,
                        &field,
                        child,
                    ),
                    child_exactly_live: right_status == Some(LIVE),
                    child_absent: right_status.is_none(),
                    field_null: right_null,
                };
                match join_cond_link(left_side, right_side, stably_guarded.contains(&child)) {
                    CondLink::Absent | CondLink::Must => {}
                    CondLink::Conditional => {
                        one_sided.insert(child);
                        cond_children.insert(child);
                    }
                    CondLink::Partial => {
                        one_sided.insert(child);
                    }
                }
            }
            if !one_sided.is_empty() {
                partial
                    .entry(owner)
                    .or_default()
                    .insert(field.clone(), one_sided);
            }
            if !cond_children.is_empty() {
                conditional
                    .entry(owner)
                    .or_default()
                    .insert(field.clone(), cond_children);
            }
            joined.insert(field, union);
        }
        if joined.is_empty() {
            state.field_links.remove(&owner);
        } else {
            state.field_links.insert(owner, joined);
        }
    }
    state.partial_links = partial;
    state.conditional_links = conditional;
}

/// A store into `owner`'s `field` wrote the link on this path: it holds on
/// every path from here.
pub(super) fn stored(state: &mut AbstractState, owner: usize, field: &str) {
    if let Some(fields) = state.partial_links.get_mut(&owner) {
        fields.remove(field);
        if fields.is_empty() {
            state.partial_links.remove(&owner);
        }
    }
    if let Some(fields) = state.conditional_links.get_mut(&owner) {
        fields.remove(field);
        if fields.is_empty() {
            state.conditional_links.remove(&owner);
        }
    }
}

/// Drop every partial and conditional triple whose link a transfer removed.
pub(super) fn prune(state: &mut AbstractState) {
    if !state.partial_links.is_empty() {
        let links = &state.field_links;
        state.partial_links.retain(|owner, fields| {
            fields.retain(|field, children| {
                match links.get(owner).and_then(|linked| linked.get(field)) {
                    Some(linked) => children.retain(|child| linked.contains(child)),
                    None => children.clear(),
                }
                !children.is_empty()
            });
            !fields.is_empty()
        });
    }
    if !state.conditional_links.is_empty() {
        let partial = &state.partial_links;
        state.conditional_links.retain(|owner, fields| {
            fields.retain(|field, children| {
                match partial.get(owner).and_then(|p| p.get(field)) {
                    Some(p) => children.retain(|child| p.contains(child)),
                    None => children.clear(),
                }
                !children.is_empty()
            });
            !fields.is_empty()
        });
    }
}

/// Card CG04-LOOP-SITE-GENERATIONS' shift renames `from` to `into`: the
/// partial triples follow, as the field links do. Any conditional triple
/// touching `from` is dropped (demoting it to `Partial`), because a loop
/// generation shift never preserves one-arm conditional escape.
pub(super) fn rename(state: &mut AbstractState, from: usize, into: usize) {
    if let Some(fields) = state.partial_links.remove(&from) {
        let merged = state.partial_links.entry(into).or_default();
        for (field, children) in fields {
            merged.entry(field).or_default().extend(children);
        }
    }
    for fields in state.partial_links.values_mut() {
        for children in fields.values_mut() {
            if children.remove(&from) {
                children.insert(into);
            }
        }
    }
    state.conditional_links.remove(&from);
    state.conditional_links.retain(|_, fields| {
        fields.retain(|_, children| {
            children.remove(&from);
            !children.is_empty()
        });
        !fields.is_empty()
    });
}

/// Whether a read through `owner`'s `field` may not denote the linked child
/// on every path.
pub(super) fn partial_field(state: &AbstractState, owner: usize, field: &str) -> bool {
    state
        .partial_links
        .get(&owner)
        .and_then(|fields| fields.get(field))
        .is_some_and(|children| !children.is_empty())
}

/// The children an escape of `owner` reaches through field links (and
/// through the containment and field links of what it reaches), with the
/// strongest link guarantee (`CondLink`) along reaching paths.
fn reached(state: &AbstractState, owner: usize) -> BTreeMap<usize, CondLink> {
    let mut reached = BTreeMap::<usize, CondLink>::new();
    let mut pending = vec![(owner, CondLink::Must)];
    let mut expanded = BTreeSet::new();
    while let Some((site, path_link)) = pending.pop() {
        let tag = match path_link {
            CondLink::Must => 0u8,
            CondLink::Conditional => 1u8,
            CondLink::Partial | CondLink::Absent => 2u8,
        };
        if !expanded.insert((site, tag)) {
            continue;
        }
        if site != owner || path_link != CondLink::Must {
            reached
                .entry(site)
                .and_modify(|current| *current = merge_reached_link(*current, path_link))
                .or_insert(path_link);
        }
        for (field, children) in state.field_links.get(&site).into_iter().flatten() {
            for &child in children {
                let edge_link = side_cond_link(
                    children,
                    &state.partial_links,
                    &state.conditional_links,
                    site,
                    field,
                    child,
                );
                let next_link = compose_path_link(path_link, edge_link);
                pending.push((child, next_link));
            }
        }
        if site != owner {
            for &child in state.contained.get(&site).into_iter().flatten() {
                let next_link = compose_path_link(path_link, CondLink::Must);
                pending.push((child, next_link));
            }
        }
    }
    reached
}

/// Escape `owner`'s linked children (the B08 + W44-CALL-RESULT-ONE-ARM-LINK
/// escape cascade): each child it reaches is decided by [`escape_step_cond`].
/// Returns the refused children; the caller reports them
/// ([`report_escape_refusal`]).
pub(super) fn escape_cascade(state: &mut AbstractState, owner: usize) -> BTreeSet<usize> {
    let reached = reached(state, owner);
    // The links are consumed by the escape, as before: the owner's and every
    // reached child's field links, and every reached child's containment.
    state.field_links.remove(&owner);
    for site in reached.keys() {
        state.field_links.remove(site);
        state.contained.remove(site);
    }
    prune(state);
    let mut withdrawn = BTreeSet::new();
    let mut refused = BTreeSet::new();
    for (&site, &link) in &reached {
        match escape_step_cond(link, state.resources.get(&site).copied()) {
            EscapeStep::Keep => {}
            EscapeStep::Escape => {
                state.resources.insert(site, ESCAPED);
            }
            EscapeStep::Withdraw => {
                withdrawn.insert(site);
            }
            EscapeStep::Refuse => {
                refused.insert(site);
            }
        }
    }
    state.unresolved_effect_sites.extend(withdrawn);
    if !refused.is_empty() {
        mark_unresolved_effect(
            state,
            &AbstractPointer {
                targets: refused.clone(),
                ..AbstractPointer::default()
            },
        );
    }
    refused
}

/// Report an escape's refused children (see [`escape_cascade`]).
pub(super) fn report_escape_refusal(
    function: &str,
    line: usize,
    refused: &BTreeSet<usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    if refused.is_empty() {
        return;
    }
    diagnostics.insert(LegacyDiagnostic {
        function: function.to_owned(),
        line,
        kind: LegacyDiagnosticKind::Unsupported {
            description: ESCAPE_REFUSED.to_owned(),
        },
    });
}

/// The floor under every rule, at a settled exit (see the module comment).
pub(super) fn exit_backstop(
    function: &str,
    line: usize,
    state: &AbstractState,
    exempt: &BTreeSet<usize>,
    diagnostics: &mut BTreeSet<LegacyDiagnostic>,
) {
    let withheld = super::loop_generations_route::withheld(state, exempt);
    if exit_refuses(!withheld.is_empty(), !state.unmodeled) {
        diagnostics.insert(LegacyDiagnostic {
            function: function.to_owned(),
            line,
            kind: LegacyDiagnosticKind::Unsupported {
                description: EXIT_WITHHELD.to_owned(),
            },
        });
    }
}

/// Record the escape of `owner` at `line` when a child it reaches may be
/// live and is not carried on every path, or has a mixed status (census,
/// parity only; runs on every iterate, so it over-approximates the settled
/// states).
pub(super) fn record_escape_exposure(
    function: &str,
    line: usize,
    state: &AbstractState,
    owner: usize,
) {
    if !parity_enabled() {
        return;
    }
    for (child, link) in reached(state, owner) {
        let partial = link != CondLink::Must;
        let status = state.resources.get(&child).copied().unwrap_or(0);
        let unresolved = state.unresolved_effect_sites.contains(&child);
        let possibly_live = status & LIVE != 0;
        let mixed = status != LIVE && (possibly_live || status & CONTAINED != 0);
        if !((possibly_live && (partial || unresolved)) || mixed) {
            continue;
        }
        record_row(json!({
            "function": function,
            "line": line,
            "texts": [],
            "position": "field-link-escape",
            "child": format!("{child:#x}"),
            "status": status,
            "partial": partial,
            "unresolved": unresolved,
            "mixed": mixed,
            "step": escape_step_cond(link, state.resources.get(&child).copied()).code(),
            "old_route": "flow",
            "old_admitted": true,
            "new_admitted": true,
            "disagreement": false,
        }));
    }
}

#[cfg(test)]
#[path = "../tests/unit/legacy_field_link_join.rs"]
mod tests;
