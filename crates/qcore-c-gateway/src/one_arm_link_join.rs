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

//! Card **W44-CALL-RESULT-ONE-ARM-LINK**: a sound conditional one-arm field
//! link join for escaping a zero-initialized (or explicitly null-on-other-arm)
//! record under a stable branch condition.
//!
//! Consider the `rd_kafka_ElectLeaders_new` shape:
//!
//! ```c
//! r = rd_calloc(1, sizeof(*r));
//! if (partitions)
//!     r->partitions = rd_kafka_topic_partition_list_copy(partitions);
//! return r;
//! ```
//!
//! Rule 11c ([`crate::field_link_join`]) records every one-sided B08 field
//! link as `Partial` and refuses to escape a possibly-live child reached
//! through it, because a general partial link cannot distinguish a child
//! allocated inside the linking arm from a child allocated before the branch
//! that leaks on the unlinked arm, nor does it know whether the unlinked arm
//! left the member null or uninitialized.
//!
//! This module refines [`crate::field_link_join::Link`] with a fourth state,
//! [`CondLink::Conditional`], formed only when:
//!
//! 1. on the linking side, the link is `Must` or `Conditional` and the child
//!    is **exactly live**;
//! 2. on the unlinked side, the link is `Absent`, the child is **absent** from
//!    the resource map (never allocated on that path), and the record member
//!    is **provably null** (either the owner was allocated by a declared
//!    zero-filled allocator and the member was never dirtied, or the member
//!    was explicitly cleared to `NULL` on that path);
//! 3. the branch(es) separating the child's acquisition from the join are
//!    **stable** (pure conjunction over frame-protected, non-volatile,
//!    unwritten operands, with the acquisition not on any CFG cycle).
//!
//! A `Conditional` link remains a subset of `partial_links`, so reads through
//! it, container publication, move-out and correlated-guard pruning still
//! decline. Releasing the owner still does not discharge the child
//! (P-B08-SHALLOW / rule 124). Only an **escape** of the owner discharges an
//! exactly-live child reached through a single-hop `Conditional` link.
//!
//! The Lean 4 formalization is `QCore.OneArmLinkJoin`
//! (`proof/QCore/OneArmLinkJoin.lean`); [`JOIN_VECTORS`], [`ESCAPE_VECTORS`]
//! and [`COMPOSE_VECTORS`] are shared with it.

use std::collections::{BTreeMap, BTreeSet, VecDeque};

use crate::field_link_join::EscapeStep;
use crate::legacy_c::{ESCAPED, LIVE};

/// Refined field-link strength for one `(owner, field, child)` triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum CondLink {
    /// Not linked on any path reaching here.
    Absent,
    /// Linked on every path reaching here.
    Must,
    /// Linked on every path reaching here where the child exists (is live); on
    /// every other path the child does not exist and the member is provably
    /// null, separated by stable branch conditions.
    Conditional,
    /// Linked on some paths without the `Conditional` guarantee.
    Partial,
}

impl CondLink {
    #[cfg(test)]
    pub(crate) const fn code(self) -> &'static str {
        match self {
            Self::Absent => "absent",
            Self::Must => "must",
            Self::Conditional => "conditional",
            Self::Partial => "partial",
        }
    }
}

/// One side of a field-link join for a single `(owner, field, child)` triple.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SideState {
    pub(crate) link: CondLink,
    /// Whether `child` has status `Some(LIVE)` (live only) on this side.
    pub(crate) child_exactly_live: bool,
    /// Whether `child` is absent (`None`) from `resources` on this side.
    pub(crate) child_absent: bool,
    /// Whether `owner->field` is provably null on this side.
    pub(crate) field_null: bool,
}

/// Join two sides' links for one `(owner, field, child)` triple
/// (`QCore.OneArmLinkJoin.joinCondLink`).
///
/// The lattice order `Absent < Must < Conditional < Partial` ensures
/// monotonicity and worklist termination.
pub(crate) const fn join_cond_link(
    left: SideState,
    right: SideState,
    stable_guard: bool,
) -> CondLink {
    match (left.link, right.link) {
        (CondLink::Absent, CondLink::Absent) => CondLink::Absent,
        (CondLink::Must, CondLink::Must) => CondLink::Must,
        (CondLink::Conditional, CondLink::Conditional) => CondLink::Conditional,
        (CondLink::Must | CondLink::Conditional, CondLink::Absent) => {
            if stable_guard && left.child_exactly_live && right.child_absent && right.field_null {
                CondLink::Conditional
            } else {
                CondLink::Partial
            }
        }
        (CondLink::Absent, CondLink::Must | CondLink::Conditional) => {
            if stable_guard && right.child_exactly_live && left.child_absent && left.field_null {
                CondLink::Conditional
            } else {
                CondLink::Partial
            }
        }
        (CondLink::Must, CondLink::Conditional) => {
            if left.child_exactly_live {
                CondLink::Conditional
            } else {
                CondLink::Partial
            }
        }
        (CondLink::Conditional, CondLink::Must) => {
            if right.child_exactly_live {
                CondLink::Conditional
            } else {
                CondLink::Partial
            }
        }
        (CondLink::Partial, _) | (_, CondLink::Partial) => CondLink::Partial,
    }
}

/// Escape decision for one child reached through a link of strength `link`
/// (`QCore.OneArmLinkJoin.escapeStepCond`).
pub(crate) const fn escape_step_cond(link: CondLink, status: Option<u8>) -> EscapeStep {
    match status {
        None => EscapeStep::Keep,
        Some(ESCAPED) => EscapeStep::Keep,
        Some(LIVE) if matches!(link, CondLink::Must | CondLink::Conditional) => EscapeStep::Escape,
        Some(bits) if bits & LIVE != 0 => EscapeStep::Refuse,
        Some(_) => EscapeStep::Withdraw,
    }
}

/// Compose the link strength of a path to an intermediate object with the link
/// strength of an outgoing field edge (`QCore.OneArmLinkJoin.composePathLink`).
///
/// Only a single-hop `Conditional` edge from a `Must` prefix remains
/// `Conditional`; any multi-hop conditional chain or `Partial` edge demotes to
/// `Partial`.
pub(crate) const fn compose_path_link(path: CondLink, edge: CondLink) -> CondLink {
    match (path, edge) {
        (CondLink::Must, CondLink::Must) => CondLink::Must,
        (CondLink::Must, CondLink::Conditional) => CondLink::Conditional,
        _ => CondLink::Partial,
    }
}

/// Merge two reaching paths' link strengths to the same child: `Partial`
/// dominates `Conditional`, which dominates `Must`.
pub(crate) const fn merge_reached_link(one: CondLink, other: CondLink) -> CondLink {
    match (one, other) {
        (CondLink::Partial, _) | (_, CondLink::Partial) => CondLink::Partial,
        (CondLink::Conditional, _) | (_, CondLink::Conditional) => CondLink::Conditional,
        (CondLink::Must, CondLink::Must) => CondLink::Must,
        _ => CondLink::Partial,
    }
}

/// Whether a member read through `link` is permitted
/// (`QCore.OneArmLinkJoin.allowsRead`). Only `Must` permits a bound read;
/// `Conditional` and `Partial` both decline.
#[cfg(test)]
pub(crate) const fn allows_read(link: CondLink) -> bool {
    matches!(link, CondLink::Must)
}

/// Compute, for every join node `j` (in-degree >= 2) of a CFG, the set of
/// non-caller produced sites `s` whose acquisition node `n` is:
///
/// 1. reachable from `entry` and not on any CFG cycle;
/// 2. separated from `j` by at least one branch node `b` (some outgoing edge
///    of `b` reaches `n`, and another outgoing edge of `b` reaches `j` without
///    passing through `n`);
/// 3. every such splitting branch node `b` belongs to `stable_branches`.
pub(crate) fn stably_guarded_sites(
    successors: &[Vec<usize>],
    produced: &[Vec<usize>],
    entry: usize,
    stable_branches: &BTreeSet<usize>,
    excluded_sites: &BTreeSet<usize>,
) -> BTreeMap<usize, BTreeSet<usize>> {
    let count = successors.len();
    if stable_branches.is_empty() || entry >= count {
        return BTreeMap::new();
    }

    let reachable_from_entry = bfs_reachable(successors, entry, None);
    let mut in_degree = vec![0usize; count];
    for (node, succs) in successors.iter().enumerate() {
        if !reachable_from_entry[node] {
            continue;
        }
        for &succ in succs {
            if succ < count {
                in_degree[succ] += 1;
            }
        }
    }

    let join_nodes: Vec<usize> = (0..count)
        .filter(|&node| reachable_from_entry[node] && in_degree[node] >= 2)
        .collect();
    if join_nodes.is_empty() {
        return BTreeMap::new();
    }

    // Nodes that lie on at least one directed cycle.
    let on_cycle: Vec<bool> = (0..count)
        .map(|node| {
            reachable_from_entry[node]
                && successors[node]
                    .iter()
                    .any(|&succ| succ < count && bfs_reachable(successors, succ, None)[node])
        })
        .collect();

    // Reachable branch nodes (out-degree >= 2).
    let branch_nodes: Vec<usize> = (0..count)
        .filter(|&node| reachable_from_entry[node] && successors[node].len() >= 2)
        .collect();

    // Precompute reachability from each outgoing edge of every branch node
    // (without skipping any node), used to test whether `n` is reachable from
    // an edge of `b`.
    let edge_reach: BTreeMap<(usize, usize), Vec<bool>> = branch_nodes
        .iter()
        .flat_map(|&b| {
            successors[b]
                .iter()
                .enumerate()
                .map(move |(edge_idx, &succ)| {
                    ((b, edge_idx), bfs_reachable(successors, succ, None))
                })
        })
        .collect();

    let mut result: BTreeMap<usize, BTreeSet<usize>> = BTreeMap::new();
    for (acq_node, sites) in produced.iter().enumerate() {
        if !reachable_from_entry[acq_node] || on_cycle[acq_node] {
            continue;
        }
        let own_sites: Vec<usize> = sites
            .iter()
            .copied()
            .filter(|site| !excluded_sites.contains(site))
            .collect();
        if own_sites.is_empty() {
            continue;
        }
        let from_acq = bfs_reachable(successors, acq_node, None);
        // Precompute, for each branch node `b` that has an edge reaching
        // `acq_node`, which nodes are reachable from each edge of `b` WITHOUT
        // passing through `acq_node`.
        let mut avoiding_acq: BTreeMap<(usize, usize), Vec<bool>> = BTreeMap::new();
        for &b in &branch_nodes {
            let reaches_acq = (0..successors[b].len()).any(|edge_idx| {
                edge_reach
                    .get(&(b, edge_idx))
                    .is_some_and(|reach| reach[acq_node])
            });
            if !reaches_acq {
                continue;
            }
            for (edge_idx, &succ) in successors[b].iter().enumerate() {
                avoiding_acq.insert(
                    (b, edge_idx),
                    bfs_reachable(successors, succ, Some(acq_node)),
                );
            }
        }

        for &join in &join_nodes {
            if !from_acq[join] {
                continue;
            }
            let mut has_splitter = false;
            let mut all_splitters_stable = true;
            for &b in &branch_nodes {
                let mut acq_edges = Vec::new();
                for edge_idx in 0..successors[b].len() {
                    if edge_reach
                        .get(&(b, edge_idx))
                        .is_some_and(|reach| reach[acq_node])
                    {
                        acq_edges.push(edge_idx);
                    }
                }
                if acq_edges.is_empty() {
                    continue;
                }
                // `b` splits `acq_node` from `join` if some edge `e1` reaches
                // `acq_node` and some OTHER edge `e2 != e1` reaches `join`
                // without passing through `acq_node`.
                let splits = acq_edges.iter().any(|&e1| {
                    (0..successors[b].len()).any(|e2| {
                        e2 != e1 && avoiding_acq.get(&(b, e2)).is_some_and(|reach| reach[join])
                    })
                });
                if splits {
                    has_splitter = true;
                    if !stable_branches.contains(&b) {
                        all_splitters_stable = false;
                        break;
                    }
                }
            }
            if has_splitter && all_splitters_stable {
                result
                    .entry(join)
                    .or_default()
                    .extend(own_sites.iter().copied());
            }
        }
    }
    result
}

fn bfs_reachable(successors: &[Vec<usize>], start: usize, skip: Option<usize>) -> Vec<bool> {
    let count = successors.len();
    let mut visited = vec![false; count];
    if start >= count || skip == Some(start) {
        return visited;
    }
    let mut queue = VecDeque::new();
    visited[start] = true;
    queue.push_back(start);
    while let Some(node) = queue.pop_front() {
        for &succ in &successors[node] {
            if succ < count && skip != Some(succ) && !visited[succ] {
                visited[succ] = true;
                queue.push_back(succ);
            }
        }
    }
    visited
}

/// `(left_link, left_live, left_absent, left_null, right_link, right_live,
/// right_absent, right_null, stable_guard, expected)`, shared with
/// `QCore.OneArmLinkJoin.joinVectors`.
#[cfg(test)]
pub(crate) type JoinVector = (
    (&'static str, bool, bool, bool),
    (&'static str, bool, bool, bool),
    bool,
    &'static str,
);

#[cfg(test)]
pub(crate) const JOIN_VECTORS: &[JoinVector] = &[
    // Absent + Absent -> Absent
    (
        ("absent", false, true, true),
        ("absent", false, true, true),
        true,
        "absent",
    ),
    // Must + Must -> Must
    (
        ("must", true, false, false),
        ("must", true, false, false),
        true,
        "must",
    ),
    // Conditional + Conditional -> Conditional
    (
        ("conditional", true, false, false),
        ("conditional", true, false, false),
        true,
        "conditional",
    ),
    // Positive one-arm join: Must + live vs Absent + absent + null + stable -> Conditional
    (
        ("must", true, false, false),
        ("absent", false, true, true),
        true,
        "conditional",
    ),
    // Symmetric: Absent + absent + null vs Must + live + stable -> Conditional
    (
        ("absent", false, true, true),
        ("must", true, false, false),
        true,
        "conditional",
    ),
    // Conditional + live vs Absent + absent + null + stable -> Conditional
    (
        ("conditional", true, false, false),
        ("absent", false, true, true),
        true,
        "conditional",
    ),
    // Must + live vs Conditional -> Conditional
    (
        ("must", true, false, false),
        ("conditional", true, false, false),
        true,
        "conditional",
    ),
    // Negative: unstable guard -> Partial
    (
        ("must", true, false, false),
        ("absent", false, true, true),
        false,
        "partial",
    ),
    // Negative: non-zero-initialized / non-null other arm -> Partial
    (
        ("must", true, false, false),
        ("absent", false, true, false),
        true,
        "partial",
    ),
    // Negative: child exists (live) on unlinked arm (e.g. reversed condition / pre-allocated) -> Partial
    (
        ("must", true, false, false),
        ("absent", true, false, true),
        true,
        "partial",
    ),
    // Negative: child exists (released) on unlinked arm -> Partial
    (
        ("must", true, false, false),
        ("absent", false, false, true),
        true,
        "partial",
    ),
    // Negative: child not exactly live on linking arm -> Partial
    (
        ("must", false, false, false),
        ("absent", false, true, true),
        true,
        "partial",
    ),
    // Partial absorbs everything
    (
        ("partial", true, false, false),
        ("must", true, false, false),
        true,
        "partial",
    ),
    (
        ("conditional", true, false, false),
        ("partial", true, false, false),
        true,
        "partial",
    ),
];

/// `(link, tracked, live, released, escaped, contained, expected_step)`,
/// shared with `QCore.OneArmLinkJoin.escapeVectors`.
#[cfg(test)]
pub(crate) type CondEscapeVector = ((&'static str, bool, bool, bool, bool, bool), &'static str);

#[cfg(test)]
pub(crate) const ESCAPE_VECTORS: &[CondEscapeVector] = &[
    (("must", true, true, false, false, false), "escape"),
    (("conditional", true, true, false, false, false), "escape"),
    (("partial", true, true, false, false, false), "refuse"),
    (("conditional", true, true, true, false, false), "refuse"),
    (("conditional", true, true, false, true, false), "refuse"),
    (("conditional", true, true, false, false, true), "refuse"),
    (("conditional", true, false, false, true, false), "keep"),
    (("conditional", true, false, true, false, false), "withdraw"),
    (("conditional", false, false, false, false, false), "keep"),
];

/// `(path_link, edge_link, composed)`, shared with
/// `QCore.OneArmLinkJoin.composeVectors`.
#[cfg(test)]
pub(crate) const COMPOSE_VECTORS: &[(&str, &str, &str)] = &[
    ("must", "must", "must"),
    ("must", "conditional", "conditional"),
    ("must", "partial", "partial"),
    ("conditional", "must", "partial"),
    ("conditional", "conditional", "partial"),
    ("conditional", "partial", "partial"),
    ("partial", "must", "partial"),
    ("partial", "conditional", "partial"),
    ("partial", "partial", "partial"),
];

#[cfg(test)]
mod tests {
    use super::*;
    use crate::field_link_join::{CONTAINED_BIT, RELEASED_BIT};

    fn parse_link(code: &str) -> CondLink {
        match code {
            "absent" => CondLink::Absent,
            "must" => CondLink::Must,
            "conditional" => CondLink::Conditional,
            "partial" => CondLink::Partial,
            other => panic!("unknown CondLink code {other}"),
        }
    }

    #[test]
    fn join_vectors_match() {
        for &((l_code, l_live, l_abs, l_null), (r_code, r_live, r_abs, r_null), stable, expected) in
            JOIN_VECTORS
        {
            let left = SideState {
                link: parse_link(l_code),
                child_exactly_live: l_live,
                child_absent: l_abs,
                field_null: l_null,
            };
            let right = SideState {
                link: parse_link(r_code),
                child_exactly_live: r_live,
                child_absent: r_abs,
                field_null: r_null,
            };
            assert_eq!(
                join_cond_link(left, right, stable).code(),
                expected,
                "join({left:?}, {right:?}, stable={stable})"
            );
            assert_eq!(
                join_cond_link(left, right, stable),
                join_cond_link(right, left, stable),
                "join must be commutative"
            );
        }
    }

    #[test]
    fn escape_vectors_match() {
        for &((link_code, tracked, live, released, escaped, contained), expected) in ESCAPE_VECTORS
        {
            let status = tracked.then(|| {
                let mut bits = 0u8;
                if live {
                    bits |= LIVE;
                }
                if released {
                    bits |= RELEASED_BIT;
                }
                if escaped {
                    bits |= ESCAPED;
                }
                if contained {
                    bits |= CONTAINED_BIT;
                }
                bits
            });
            assert_eq!(
                escape_step_cond(parse_link(link_code), status).code(),
                expected,
                "escape({link_code}, {status:?})"
            );
        }
    }

    #[test]
    fn compose_vectors_match() {
        for &(path, edge, expected) in COMPOSE_VECTORS {
            assert_eq!(
                compose_path_link(parse_link(path), parse_link(edge)).code(),
                expected
            );
        }
    }

    #[test]
    fn reads_only_allowed_for_must() {
        assert!(allows_read(CondLink::Must));
        assert!(!allows_read(CondLink::Conditional));
        assert!(!allows_read(CondLink::Partial));
        assert!(!allows_read(CondLink::Absent));
    }

    #[test]
    fn stably_guarded_sites_cfg_cases() {
        // 0: alloc r -> 1
        // 1: if (!r) -> 2 (return 0), 3 (if partitions)
        // 2: exit
        // 3: if (partitions) -> 4 (acq child), 5 (join/return r)
        // 4: acq child -> 5
        // 5: join/return r
        let succs = vec![vec![1], vec![2, 3], vec![], vec![4, 5], vec![5], vec![]];
        let produced = vec![vec![10], vec![], vec![], vec![], vec![20], vec![]];
        let excluded = BTreeSet::new();

        // When node 3 is stable (node 1 is NOT stable): site 20 is stably guarded at join 5.
        let stable = BTreeSet::from([3]);
        let guarded = stably_guarded_sites(&succs, &produced, 0, &stable, &excluded);
        assert_eq!(guarded.get(&5), Some(&BTreeSet::from([20])));

        // When node 3 is NOT stable: site 20 is NOT stably guarded.
        let unstable = BTreeSet::from([1]);
        let guarded = stably_guarded_sites(&succs, &produced, 0, &unstable, &excluded);
        assert!(guarded.is_empty(), "{guarded:?}");

        // When node 4 lies on a cycle: site 20 is NOT stably guarded.
        let cyclic_succs = vec![
            vec![1],
            vec![2, 3],
            vec![],
            vec![4, 5],
            vec![3], // back-edge to 3!
            vec![],
        ];
        let guarded = stably_guarded_sites(&cyclic_succs, &produced, 0, &stable, &excluded);
        assert!(guarded.is_empty(), "{guarded:?}");
    }
}
