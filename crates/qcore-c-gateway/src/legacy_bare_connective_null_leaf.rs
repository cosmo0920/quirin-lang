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

//! Cards **FQ-26** (`BARE-CONNECTIVE-NULL-LEAF-REFINEMENT`, rule 5h amended)
//! and `BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS`: a call-free
//! `if`/`while`/`for`/`do`-`while` connective with a null leaf, lowered
//! through rule 5h's edges.
//!
//! The whole-condition route admits a call-free connective such as
//! `!p && n` or `p && n` as a neutral `Decides` operand: both edges are kept
//! and the null leaf refines nothing, so `if (!p && n) return; if (!p) return;
//! k_free(p);` accused a leak on a path where `p` is null, and
//! `while (p && n) { k_free(p); p = 0; } k_free(p);` could not refine `p` on
//! the loop edges. The same test wrapped in `__builtin_expect` already reaches
//! rule 5h's desugaring and is decided by it. This hook hands the bare
//! expression to the same desugaring (`condition_plan`, unchanged:
//! `legacy_condition_desugar.rs` is a pinned reading-site artifact) and keeps
//! the plan only when [`crate::bare_connective_null_leaf::admit`] holds: the
//! position is `Branch`, `Loop`, `ForLoop`, or `DoWhile` (never `Switch`), the
//! expression was admitted as neutral, is no single null or distinct test, is
//! lexically pure, and its plan consists of `BranchOnNull` and `NoOp` nodes
//! only, with at least one `BranchOnNull`. Any other outcome restores the
//! probe state and leaves the neutral reading in place.

use super::condition_desugar::{ConditionPlan, Position, Target};
use super::{
    LegacyCfgNode, LegacyInstruction, Parser, Token, condition_acquisition_route as acquisition,
};
use crate::bare_connective_null_leaf::{admit, pure};

impl Parser<'_> {
    /// The plan of a call-free `if`/`while`/`for`/`do`-`while` condition the
    /// whole-condition route admitted as neutral, when its null leaves can
    /// refine their edges.
    pub(super) fn bare_connective_null_plan(
        &mut self,
        condition: &[Token],
        position: Position,
        supported: bool,
        whole_test: bool,
    ) -> Option<Box<ConditionPlan>> {
        if !matches!(
            position,
            Position::Branch | Position::Loop | Position::ForLoop | Position::DoWhile
        ) || condition.is_empty()
        {
            return None;
        }
        let texts = condition
            .iter()
            .map(|token| token.text.as_str())
            .collect::<Vec<_>>();
        let lexically_pure = pure(&texts) && !acquisition::holds_real_call(condition);
        // The first three premises are asked before any plan is built.
        if !admit(supported, whole_test, lexically_pure, true, true) {
            return None;
        }
        let saved = self.probe_state();
        let plan = self.condition_plan(condition, position).ok();
        let (all_null_or_neutral, some_null) = plan.as_ref().map_or((false, false), |plan| {
            let null = |instruction: &LegacyInstruction| {
                matches!(instruction, LegacyInstruction::BranchOnNull { .. })
            };
            (
                plan.nodes.iter().all(|node| {
                    null(&node.instruction) || matches!(node.instruction, LegacyInstruction::NoOp)
                }),
                plan.nodes.iter().any(|node| null(&node.instruction)),
            )
        });
        match plan {
            Some(plan)
                if admit(
                    supported,
                    whole_test,
                    lexically_pure,
                    all_null_or_neutral,
                    some_null,
                ) =>
            {
                Some(Box::new(plan))
            }
            _ => {
                self.restore_probe_state(&saved);
                None
            }
        }
    }
}

/// Card `BARE-CONNECTIVE-NULL-LEAF-LOOP-POSITIONS` (constraint 5c):
/// `connect_plan` (in the pinned `legacy_condition_desugar.rs`) marks direct
/// `Target::False` edges with `loop_exit_edge`. In a disjunctive loop
/// condition such as `while (p || n)`, a decision node's only path to
/// `Target::False` passes through another plan node (`Node(1)`). If a plan
/// node has no direct `loop_exit_edge` yet and exactly one of its successors
/// can reach `Target::False`, mark that successor as its `loop_exit_edge` so
/// pruning an infeasible branch never orphans the loop's continuation.
pub(super) fn mark_indirect_loop_exit_edges(
    plan: &ConditionPlan,
    nodes: &mut [LegacyCfgNode],
    plan_start: usize,
) {
    let n = plan.nodes.len();
    let mut can_reach_false = vec![false; n];
    loop {
        let mut changed = false;
        for (i, node) in plan.nodes.iter().enumerate() {
            if can_reach_false[i] {
                continue;
            }
            let reaches = node.successors.iter().any(|target| match target {
                Target::False => true,
                Target::Node(next) => can_reach_false[*next],
                Target::True => false,
            });
            if reaches {
                can_reach_false[i] = true;
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
    for (i, node) in plan.nodes.iter().enumerate() {
        let cfg_id = plan_start + i;
        // Only a decision has an edge a value may prune: a call of the plan
        // has one successor and leaves no loop.
        if node.successors.len() < 2
            || nodes[cfg_id].loop_exit_edge.is_some()
            || nodes[cfg_id].successors.len() != node.successors.len()
        {
            continue;
        }
        let mut exit_reaching =
            node.successors
                .iter()
                .enumerate()
                .filter(|(_, target)| match target {
                    Target::False => true,
                    Target::Node(next) => can_reach_false[*next],
                    Target::True => false,
                });
        if let (Some((edge, _)), None) = (exit_reaching.next(), exit_reaching.next()) {
            nodes[cfg_id].loop_exit_edge = Some(edge);
        }
    }
}
