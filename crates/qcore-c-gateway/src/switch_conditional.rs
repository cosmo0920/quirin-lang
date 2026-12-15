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

//! Card **FQ-23** (follow-up K6-SWITCH-CONDITIONAL-TYPEDEF-BASE), gateway
//! rule 10za: a `switch` whose controlling expression holds a value `?:`
//! (or a value connective) that every older switch route refused is lowered
//! as rule 10z lowers the declaration of a fresh scalar temporary.
//!
//! C evaluates a switch's controlling expression exactly once, before control
//! jumps to the selected case (C11 6.8.4.2p4), so `switch (F) S` performs
//! exactly the events of `T t = F; switch (t) S` for a fresh automatic `t`
//! whose address is never taken: the temporary's store and read reach no
//! storage any other event can. Rule 10z already lowers that declaration by
//! branching on the region's deciding operand, each edge carrying `F` with
//! only the arm C evaluates there; this rule hands it `F` itself (no
//! declaration is synthesised, and the temporary, which nothing reads but the
//! dispatch, is not modelled). The switch then dispatches on that value
//! without reading storage: the CFG already makes every case entry (and the
//! continuation when no `default` exists) a successor, so the dispatch keeps
//! its over-approximation and no case is pruned by value.
//!
//! librdkafka's `rd_kafka_event_name` spells
//! `switch (rkev ? rkev->rko_evtype : 0x0)` over a formal
//! `const rd_kafka_event_t *rkev`, a defining struct typedef the lexical
//! switch routes do not read, and the elaborated condition route has no value
//! form for `?:`. The same expression through a temporary was already
//! decided by rule 10z.
//!
//! [`admits`] is the decision on the facts the hook reads: the rule is asked
//! only after every older switch route refused (hard invariant 3), and admits
//! only when rule 10z's region reading, every deciding operand and every edge
//! decided. Any refusal keeps the switch's own refusal byte for byte.
//! The Lean model is `QCore.SwitchConditional`, bound by the
//! `decision-vectors/1` rows of `tests/vectors/switch_conditional.vectors.json`.
//! Faithful Clang extraction and node matching are trust boundary 28.

/// The facts rule 10za decides one switch's controlling expression on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct SwitchFacts {
    /// Every older switch route (the lexical gate, the contracted call, the
    /// typed access, the call-bearing plan) refused the expression.
    pub(crate) older_refused: bool,
    /// Rule 10z read the expression's value regions (one Clang node, regions
    /// found through transparent positions, the order premise, at most eight
    /// leaves).
    pub(crate) regions_read: bool,
    /// Every deciding operand was decided by the `if` statement's routes.
    pub(crate) deciding_decided: bool,
    /// Every edge's expression was lowered by the statement position's older
    /// routes or its elaborated events.
    pub(crate) edges_decided: bool,
}

/// The decision: admitted only when every fact holds.
pub(crate) const fn admits(facts: SwitchFacts) -> bool {
    facts.older_refused && facts.regions_read && facts.deciding_decided && facts.edges_decided
}

/// The decision on the Rust's terms, one argument per fact (the vectors'
/// call style).
#[cfg(test)]
pub(crate) const fn decide(
    older_refused: bool,
    regions_read: bool,
    deciding_decided: bool,
    edges_decided: bool,
) -> bool {
    admits(SwitchFacts {
        older_refused,
        regions_read,
        deciding_decided,
        edges_decided,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_fact_is_needed() {
        let all = SwitchFacts {
            older_refused: true,
            regions_read: true,
            deciding_decided: true,
            edges_decided: true,
        };
        assert!(admits(all));
        for drop in 0..4 {
            let mut facts = all;
            match drop {
                0 => facts.older_refused = false,
                1 => facts.regions_read = false,
                2 => facts.deciding_decided = false,
                _ => facts.edges_decided = false,
            }
            assert!(!admits(facts), "fact {drop} dropped still admits");
        }
    }

    /// The shared `decision-vectors/1` rows (`QCore.SwitchConditional`).
    #[test]
    fn decision_vectors_hold() {
        let vf = crate::decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/switch_conditional.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "switch_conditional",
            |row| {
                decide(
                    row.bool("older_refused"),
                    row.bool("regions_read"),
                    row.bool("deciding_decided"),
                    row.bool("edges_decided"),
                )
            },
            crate::decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 16);
        harness.finish();
    }
}
