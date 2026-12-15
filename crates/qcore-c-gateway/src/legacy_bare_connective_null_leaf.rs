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

//! Card **FQ-26** (`BARE-CONNECTIVE-NULL-LEAF-REFINEMENT`, rule 5h amended):
//! a call-free `if` connective with a null leaf, lowered through rule 5h's
//! edges.
//!
//! The whole-condition route admits a call-free connective such as
//! `!p && n` as a neutral `Decides` operand: both edges are kept and the null
//! leaf refines nothing, so `if (!p && n) return; if (!p) return; k_free(p);`
//! accused a leak on a path where `p` is null. The same test wrapped in
//! `__builtin_expect` already reaches rule 5h's desugaring and is decided by
//! it. This hook hands the bare expression to the same desugaring
//! (`condition_plan`, unchanged: `legacy_condition_desugar.rs` is a pinned
//! reading-site artifact) and keeps the plan only when
//! [`crate::bare_connective_null_leaf::admit`] holds: the expression was
//! admitted as neutral, is no single null or distinct test, is lexically pure,
//! and its plan consists of `BranchOnNull` and `NoOp` nodes only, with at
//! least one `BranchOnNull`. Any other outcome restores the probe state and
//! leaves the neutral reading in place. Only the `if` position asks.

use super::condition_desugar::{ConditionPlan, Position};
use super::{LegacyInstruction, Parser, Token, condition_acquisition_route as acquisition};
use crate::bare_connective_null_leaf::{admit, pure};

impl Parser<'_> {
    /// The plan of a call-free `if` condition the whole-condition route
    /// admitted as neutral, when its null leaves can refine their edges.
    pub(super) fn bare_connective_null_plan(
        &mut self,
        condition: &[Token],
        supported: bool,
        whole_test: bool,
    ) -> Option<Box<ConditionPlan>> {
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
        let plan = self.condition_plan(condition, Position::Branch).ok();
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
