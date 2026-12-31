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

//! Card **AG1-FORMAL-ARRAY-ELEMENTS-RELEASED**: fail-closed admission of
//! releasing elements of a caller's unrebound formal pointer array in a
//! top-level canonical counted loop (`for (i = 0; i < cnt; i++) X_destroy(arr[i]);`,
//! optionally guarded by `if (arr[i])` / `if (!arr[i]) continue;`).
//!
//! # Scope and soundness
//!
//! Existing `W43-INDEXED-RESOURCE-COLLECTIONS` tracks only heap arrays this
//! body acquired (`CollectionOwners::owner` excludes `caller_sites` and
//! unbound formals). Helpers such as librdkafka's `*_destroy_array` iterate
//! over a caller's formal pointer array `T **arr` from `0` to `cnt`, release
//! each element via a contracted one-argument heap releaser with
//! `ResourceReturnMode::None`, and keep `arr` itself.
//!
//! Admission is strictly fail-closed and requires every premise of
//! [`Premises`]:
//! 1. `arr` is a formal parameter declared `T **arr` (non-volatile,
//!    non-`_Atomic`, frame-protected, non-descriptor);
//! 2. the subscript index is a plain counter name `i` (never a literal or
//!    post-increment);
//! 3. `arr` is never written, rebound, aliased/copied, escaped, or released
//!    anywhere in the body (and at transfer time `state.pointers.get(arr)` is
//!    `None`);
//! 4. there is exactly one `ElementRelease` and zero `ElementStore` nodes for
//!    `arr` in the CFG;
//! 5. the `ElementRelease` executes inside a single top-level canonical
//!    counted loop `for (i = 0; i < bound; i++)` over the same index `i` (no
//!    bypass of the header's body edge, no outer loop re-entering the header,
//!    at most one execution per iteration);
//! 6. any `BranchOnElementNull` for `arr` is either absent or a single guard
//!    on the same `(arr, i)` inside the same loop body, before the release,
//!    with the release unreachable from the guard's null edge.
//!
//! Any body with an admitted formal-array element release **withholds** plain
//! summary publication (`withholds_summary`), so no caller in the same
//! translation unit can treat the array's elements as merely borrowed.
//!
//! The Lean 4 parity model is `QCore.FormalArrayElementRelease`.

use std::collections::{BTreeSet, VecDeque};

/// CFG node IDs admitted as formal-array element releases and their optional
/// guarding null branches.
#[derive(Clone, Debug, Default, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub struct FormalArrayElementReleases {
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub release_nodes: BTreeSet<usize>,
    #[serde(default, skip_serializing_if = "BTreeSet::is_empty")]
    pub null_branch_nodes: BTreeSet<usize>,
}

impl FormalArrayElementReleases {
    pub fn is_empty(&self) -> bool {
        self.release_nodes.is_empty() && self.null_branch_nodes.is_empty()
    }

    pub fn admits_release(&self, node_id: usize) -> bool {
        self.release_nodes.contains(&node_id)
    }

    pub fn admits_null_branch(&self, node_id: usize) -> bool {
        self.null_branch_nodes.contains(&node_id)
    }

    /// Any body that releases elements of a formal array withholds plain
    /// summary publication so callers cannot treat the array as merely
    /// borrowed.
    pub fn withholds_summary(&self) -> bool {
        !self.is_empty()
    }
}

/// Static premises for admitting a formal-array element release
/// (`QCore.FormalArrayElementRelease.Premises`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Premises {
    /// Base is a formal parameter declared `T **base` (non-volatile,
    /// non-`_Atomic`, frame-protected, non-descriptor).
    pub formal_pointer_array: bool,
    /// Subscript index is a plain counter name (never a literal or
    /// post-increment).
    pub index_is_counter_name: bool,
    /// Base is never written, rebound, aliased/copied, escaped, or released
    /// anywhere in the body.
    pub formal_unrebound_and_unreleased: bool,
    /// Exactly one `ElementRelease` and zero `ElementStore` nodes for `base`
    /// exist in the CFG.
    pub unique_release_for_base: bool,
    /// Release is inside a top-level canonical counted loop over the same
    /// index (no entry bypass, no outer loop re-entering header, at most once
    /// per iteration).
    pub enclosed_in_single_counted_loop: bool,
    /// Optional `BranchOnElementNull` guard for `base` is either absent or a
    /// single valid guard on `(base, index)` before the release, with the
    /// release unreachable from its null edge.
    pub null_guard_valid: bool,
}

/// `QCore.FormalArrayElementRelease.admitted`: exact conjunction of all six
/// static premises.
pub const fn admitted(p: Premises) -> bool {
    p.formal_pointer_array
        && p.index_is_counter_name
        && p.formal_unrebound_and_unreleased
        && p.unique_release_for_base
        && p.enclosed_in_single_counted_loop
        && p.null_guard_valid
}

/// `QCore.FormalArrayElementRelease.runtimeAdmitted`: transfer-time gate
/// requiring both static admission and that the formal base is still unbound
/// in `state.pointers`.
pub const fn runtime_admitted(static_admitted: bool, base_is_unbound_in_state: bool) -> bool {
    static_admitted && base_is_unbound_in_state
}

/// `QCore.FormalArrayElementRelease.summaryWithheld`: whether plain summary
/// publication must be withheld.
pub const fn summary_withheld(any_admitted: bool) -> bool {
    any_admitted
}

/// Nodes reachable from `start` in `adj` without entering any node in
/// `forbidden`.
pub(crate) fn reachable_without_entering(
    adj: &[Vec<usize>],
    start: usize,
    forbidden: &BTreeSet<usize>,
) -> BTreeSet<usize> {
    let mut visited = BTreeSet::new();
    if start >= adj.len() || forbidden.contains(&start) {
        return visited;
    }
    let mut queue = VecDeque::from([start]);
    visited.insert(start);
    while let Some(node) = queue.pop_front() {
        for &succ in &adj[node] {
            if succ < adj.len() && !forbidden.contains(&succ) && visited.insert(succ) {
                queue.push_back(succ);
            }
        }
    }
    visited
}

/// Nodes reachable from `start` in `adj` without traversing `forbidden_edge`.
pub(crate) fn reachable_without_edge(
    adj: &[Vec<usize>],
    start: usize,
    forbidden_edge: (usize, usize),
) -> BTreeSet<usize> {
    let mut visited = BTreeSet::new();
    if start >= adj.len() {
        return visited;
    }
    let mut queue = VecDeque::from([start]);
    visited.insert(start);
    while let Some(node) = queue.pop_front() {
        for &succ in &adj[node] {
            if succ < adj.len() && (node, succ) != forbidden_edge && visited.insert(succ) {
                queue.push_back(succ);
            }
        }
    }
    visited
}

/// Description of one counted loop `(header, body_start, exit_start, boundary)`
/// enclosing an `ElementRelease`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct CountedLoopShape {
    pub header: usize,
    pub body_start: usize,
    pub exit_start: usize,
    /// Iteration-boundary nodes: `{header}` union all `CountedLoopStep` nodes
    /// for the same index reachable from `body_start` without crossing `header`.
    pub boundary: BTreeSet<usize>,
}

/// Whether `release` executes at most once per iteration of `loop_shape`, is
/// reachable only through `loop_shape.header -> loop_shape.body_start`, and
/// `loop_shape.header` is not re-entered after `loop_shape.exit_start`.
pub(crate) fn release_enclosed_in_loop(
    adj: &[Vec<usize>],
    entry: usize,
    release: usize,
    loop_shape: &CountedLoopShape,
) -> bool {
    if loop_shape.boundary.len() < 2 {
        // Must have at least the header and one CountedLoopStep.
        return false;
    }
    // 1. Release is inside the loop body (reachable from body_start without
    //    crossing header or step).
    let in_body = reachable_without_entering(adj, loop_shape.body_start, &loop_shape.boundary);
    if !in_body.contains(&release) {
        return false;
    }
    // 2. Every path from entry to release must traverse header -> body_start.
    let without_body_edge =
        reachable_without_edge(adj, entry, (loop_shape.header, loop_shape.body_start));
    if without_body_edge.contains(&release) {
        return false;
    }
    // 3. No outer loop can re-enter header after exit_start.
    let after_exit = reachable_without_entering(adj, loop_shape.exit_start, &BTreeSet::new());
    if after_exit.contains(&loop_shape.header) {
        return false;
    }
    // 4. Release cannot reach itself again within the same iteration.
    for &succ in &adj[release] {
        let again = reachable_without_entering(adj, succ, &loop_shape.boundary);
        if again.contains(&release) {
            return false;
        }
    }
    true
}

/// Whether an optional `BranchOnElementNull` node `guard` (with `null_succ` as
/// the successor taken when `arr[i]` is null) validly guards `release` inside
/// `loop_shape`.
pub(crate) fn null_guard_valid_in_loop(
    adj: &[Vec<usize>],
    entry: usize,
    release: usize,
    guard: usize,
    null_succ: usize,
    loop_shape: &CountedLoopShape,
) -> bool {
    // 1. Guard is inside the same loop body and cannot bypass header -> body_start.
    let in_body = reachable_without_entering(adj, loop_shape.body_start, &loop_shape.boundary);
    if !in_body.contains(&guard) {
        return false;
    }
    let without_body_edge =
        reachable_without_edge(adj, entry, (loop_shape.header, loop_shape.body_start));
    if without_body_edge.contains(&guard) {
        return false;
    }
    // 2. Guard is not reachable after release in the same iteration (no UAF test).
    for &succ in &adj[release] {
        let after_release = reachable_without_entering(adj, succ, &loop_shape.boundary);
        if after_release.contains(&guard) {
            return false;
        }
    }
    // 3. Release is not reachable from the null branch in the same iteration.
    let from_null = reachable_without_entering(adj, null_succ, &loop_shape.boundary);
    if from_null.contains(&release) {
        return false;
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Decision vectors matching `QCore.FormalArrayElementRelease.decision_vectors_hold`.
    const DECISION_VECTORS: &[(Premises, bool)] = &[
        // All premises hold -> admitted.
        (
            Premises {
                formal_pointer_array: true,
                index_is_counter_name: true,
                formal_unrebound_and_unreleased: true,
                unique_release_for_base: true,
                enclosed_in_single_counted_loop: true,
                null_guard_valid: true,
            },
            true,
        ),
        // Non-formal / local array -> refused.
        (
            Premises {
                formal_pointer_array: false,
                index_is_counter_name: true,
                formal_unrebound_and_unreleased: true,
                unique_release_for_base: true,
                enclosed_in_single_counted_loop: true,
                null_guard_valid: true,
            },
            false,
        ),
        // Literal or non-counter index -> refused.
        (
            Premises {
                formal_pointer_array: true,
                index_is_counter_name: false,
                formal_unrebound_and_unreleased: true,
                unique_release_for_base: true,
                enclosed_in_single_counted_loop: true,
                null_guard_valid: true,
            },
            false,
        ),
        // Rebound or released formal -> refused.
        (
            Premises {
                formal_pointer_array: true,
                index_is_counter_name: true,
                formal_unrebound_and_unreleased: false,
                unique_release_for_base: true,
                enclosed_in_single_counted_loop: true,
                null_guard_valid: true,
            },
            false,
        ),
        // Multiple releases or store on base -> refused.
        (
            Premises {
                formal_pointer_array: true,
                index_is_counter_name: true,
                formal_unrebound_and_unreleased: true,
                unique_release_for_base: false,
                enclosed_in_single_counted_loop: true,
                null_guard_valid: true,
            },
            false,
        ),
        // Not in a single top-level counted loop -> refused.
        (
            Premises {
                formal_pointer_array: true,
                index_is_counter_name: true,
                formal_unrebound_and_unreleased: true,
                unique_release_for_base: true,
                enclosed_in_single_counted_loop: false,
                null_guard_valid: true,
            },
            false,
        ),
        // Invalid null guard (UAF after release or release on null branch) -> refused.
        (
            Premises {
                formal_pointer_array: true,
                index_is_counter_name: true,
                formal_unrebound_and_unreleased: true,
                unique_release_for_base: true,
                enclosed_in_single_counted_loop: true,
                null_guard_valid: false,
            },
            false,
        ),
    ];

    #[test]
    fn decision_vectors_match_lean_parity() {
        for &(premises, expected) in DECISION_VECTORS {
            assert_eq!(admitted(premises), expected, "{premises:?}");
        }
        assert!(runtime_admitted(true, true));
        assert!(!runtime_admitted(true, false));
        assert!(!runtime_admitted(false, true));
        assert!(!runtime_admitted(false, false));
        assert!(summary_withheld(true));
        assert!(!summary_withheld(false));
    }

    #[test]
    fn canonical_counted_loop_admits_unguarded_and_guarded_releases() {
        // 0: init -> 1 (header)
        // 1: header -> [2 (body), 4 (exit)]
        // 2: release -> 3 (step)
        // 3: step -> 1
        // 4: exit -> []
        let adj = vec![vec![1], vec![2, 4], vec![3], vec![1], vec![]];
        let shape = CountedLoopShape {
            header: 1,
            body_start: 2,
            exit_start: 4,
            boundary: BTreeSet::from([1, 3]),
        };
        assert!(release_enclosed_in_loop(&adj, 0, 2, &shape));

        // Guarded: 1 -> [2 (guard), 5 (exit)], 2 -> [3 (release), 4 (step)], 3 -> 4, 4 -> 1
        let adj_guarded = vec![vec![1], vec![2, 5], vec![3, 4], vec![4], vec![1], vec![]];
        let shape_guarded = CountedLoopShape {
            header: 1,
            body_start: 2,
            exit_start: 5,
            boundary: BTreeSet::from([1, 4]),
        };
        assert!(release_enclosed_in_loop(&adj_guarded, 0, 3, &shape_guarded));
        // null_succ is 4 (step), non-null is 3 (release)
        assert!(null_guard_valid_in_loop(
            &adj_guarded,
            0,
            3,
            2,
            4,
            &shape_guarded
        ));
        // Inverted guard: null_succ is 3 (release) -> refused!
        assert!(!null_guard_valid_in_loop(
            &adj_guarded,
            0,
            3,
            2,
            3,
            &shape_guarded
        ));
    }

    #[test]
    fn outer_loop_or_inner_repeat_or_uaf_guard_is_refused() {
        // Outer loop: exit (4) jumps back to init (0) -> header (1) re-entered!
        let adj_outer = vec![vec![1], vec![2, 4], vec![3], vec![1], vec![0, 5], vec![]];
        let shape_outer = CountedLoopShape {
            header: 1,
            body_start: 2,
            exit_start: 4,
            boundary: BTreeSet::from([1, 3]),
        };
        assert!(!release_enclosed_in_loop(&adj_outer, 0, 2, &shape_outer));

        // Inner repeat: release (2) can loop back to itself before step (3).
        let adj_inner = vec![vec![1], vec![2, 4], vec![2, 3], vec![1], vec![]];
        let shape_inner = CountedLoopShape {
            header: 1,
            body_start: 2,
            exit_start: 4,
            boundary: BTreeSet::from([1, 3]),
        };
        assert!(!release_enclosed_in_loop(&adj_inner, 0, 2, &shape_inner));

        // UAF guard after release: 1 -> [2 (release), 5], 2 -> 3 (guard), 3 -> [4, 4], 4 -> 1
        let adj_uaf = vec![vec![1], vec![2, 5], vec![3], vec![4, 4], vec![1], vec![]];
        let shape_uaf = CountedLoopShape {
            header: 1,
            body_start: 2,
            exit_start: 5,
            boundary: BTreeSet::from([1, 4]),
        };
        assert!(!null_guard_valid_in_loop(&adj_uaf, 0, 2, 3, 4, &shape_uaf));
    }
}
