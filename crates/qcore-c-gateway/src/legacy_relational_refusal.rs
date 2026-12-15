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

//! Card **RELATIONAL-REFUSAL-PROVISIONAL-LEAK** (gateway rule 11r amended,
//! (12); rule 12m amended): a refused rule 11r or 12m test withholds the
//! call's custody effect the way every other refused statement does.
//!
//! Rule 11r's `if` plan (`legacy_relational_post.rs`,
//! `relational_condition_plan`) and rule 12m's (`legacy_handoff_direct.rs`,
//! `handoff_condition_plan`) end a test they cannot decide as a one-node plan:
//! the named refusal, branching to both exits. The refused hand-on rule
//! (`legacy_refused_operands.rs`) then decides what the refusal may have done
//! to the identities the condition hands on, and it reads a refusal's
//! position from its text: one that names a condition reads the line's
//! condition table, every other one its statement table. These refusals name
//! no condition (`relational-untested`, `callback-handoff-direct`, or the
//! classifier's own refusal of a class call), so they read the statement
//! table, which on a line holding only the test (the stored-return rewrite
//! moves the call into the condition) names nothing. The call's actuals kept
//! their `LIVE` status past a call of unknown effect, and an exit later
//! accused them of a leak the refused call may have discharged: a provisional
//! `Unsafe` resting on an assumed effect, not a validated violation
//! (`CALL-BOUNDARY-ACCEPTANCE-HARNESS`, all ten refused assignment-form
//! `object_*` fixtures; rule 11r(2)'s spanning guards and rule 12m's refused
//! stores alike when the test has its own line).
//!
//! The repair is positional, not textual: the parser records the line of each
//! `if` whose rule 11r or 12m plan is such a refusal ([`Parser::note_refused_test`]),
//! and [`carry`] marks that line's hand-on table, so a refused node there
//! reads both tables. The rule only ever adds to `unresolved_effect_sites`
//! (it withdraws accusations and discharges nothing), and the refusal stays
//! the row's leaf, so no row can become `Safe` through it, and a refused node
//! reads at least what it read before, so no row can lose a withdrawal.

use std::collections::BTreeSet;

use super::condition_desugar::{ConditionPlan, PlanNode, Target};
use super::refused_operands::LineReads;
use super::{LegacyInstruction, Parser, PublicationFacts};

/// Whether `plan` is a test plan's named refusal: one node, an `Unknown`
/// instruction, branching to both exits.
pub(super) fn is_refused_test(plan: &ConditionPlan) -> bool {
    matches!(
        plan.nodes.as_slice(),
        [PlanNode {
            instruction: LegacyInstruction::Unknown { .. },
            successors,
        }] if successors.as_slice() == [Target::True, Target::False]
    )
}

impl Parser<'_> {
    /// Record `line` when `plan`, rule 11r's or rule 12m's plan of the `if`
    /// condition on that line, is its named refusal.
    pub(super) fn note_refused_test(&self, line: usize, plan: Option<&ConditionPlan>) {
        if plan.is_some_and(is_refused_test) {
            self.refused_tests.borrow_mut().insert(line);
        }
    }
}

/// Mark each recorded line's hand-on table as a refused test's.
pub(super) fn mark(reads: &mut LineReads, lines: &BTreeSet<usize>) {
    for line in lines {
        reads.entry(*line).or_default().refused_test = true;
    }
}

/// The publication facts with every recorded line marked ([`mark`]).
pub(super) fn carry(
    mut publications: PublicationFacts,
    lines: &BTreeSet<usize>,
) -> PublicationFacts {
    mark(&mut publications.line_reads, lines);
    publications
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::legacy_c::RefusedWrites;

    fn refusal(successors: Vec<Target>) -> ConditionPlan {
        ConditionPlan {
            nodes: vec![PlanNode {
                instruction: LegacyInstruction::Unknown {
                    description: "call to `f` (relational-untested)".to_owned(),
                    writes: RefusedWrites::Unbounded,
                },
                successors,
            }],
            entry: 0,
            observations: Default::default(),
        }
    }

    #[test]
    fn only_a_one_node_refusal_branching_to_both_exits_is_a_refused_test() {
        assert!(is_refused_test(&refusal(vec![Target::True, Target::False])));
        assert!(!is_refused_test(&refusal(vec![Target::True])));
        let decided = ConditionPlan {
            nodes: vec![
                PlanNode {
                    instruction: LegacyInstruction::NoOp,
                    successors: vec![Target::Node(1)],
                },
                PlanNode {
                    instruction: LegacyInstruction::NoOp,
                    successors: vec![Target::True, Target::False],
                },
            ],
            entry: 0,
            observations: Default::default(),
        };
        assert!(!is_refused_test(&decided));
    }

    #[test]
    fn marking_adds_a_line_and_keeps_its_tables() {
        let mut reads = LineReads::new();
        reads.entry(4).or_default();
        mark(&mut reads, &BTreeSet::from([4, 9]));
        assert!(reads[&4].refused_test && reads[&9].refused_test);
        assert!(reads[&9].condition.is_empty() && reads[&9].statement.is_empty());
    }
}
