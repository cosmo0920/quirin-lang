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

//! Card **SOURCE-REVIEW-FOR-INCREMENT-ORDER** (gateway rule 11rc): where a
//! pass of a loop body goes next, for the source review's must-initialize
//! walk (`index_extent/source_observations.rs`).
//!
//! The walk reads a loop body once, from the state at the first condition
//! test, so it must read the loop's parts in the order a first pass runs
//! them. A `for (init; cond; inc) body` runs `init`, `cond`, `body`, then
//! `inc`: the increment's writes reach only later passes, never the first
//! pass's body. A pass ends by falling through, by `continue`, by `break` or
//! by leaving the function (`return`, `goto`). [`next_part`] says which part
//! each end reaches: a fall-through or a `continue` reaches a `for`'s
//! increment and a `while`'s or `do`'s condition; a `break` reaches the
//! loop's exit, skipping the increment; leaving reaches neither.
//! [`rejoins_pass`] is the walk's question: whether a pass end's state joins
//! the state the next part is read from. Model:
//! `QCore.SourceReviewForIncrementOrder`, bound by
//! `tests/vectors/loop_walk_order.vectors.json`.

/// The loop statement whose body a pass runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoopKind {
    For,
    While,
    Do,
}

/// How one pass of the body ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PassEnd {
    /// The last statement of the body completes.
    FallThrough,
    /// A `continue` whose target is this loop.
    Continue,
    /// A `break` whose target is this loop.
    Break,
    /// A `return`, or a `goto` out of the loop.
    Leave,
}

/// The part of the loop (or of the function) a pass end reaches next.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Next {
    /// A `for` statement's increment, then its condition.
    Increment,
    /// A `while` or `do` statement's condition.
    Condition,
    /// The statement after the loop.
    Exit,
    /// Outside the loop's control flow.
    Outside,
}

#[must_use]
pub fn next_part(kind: LoopKind, end: PassEnd) -> Next {
    match (kind, end) {
        (LoopKind::For, PassEnd::FallThrough | PassEnd::Continue) => Next::Increment,
        (LoopKind::While | LoopKind::Do, PassEnd::FallThrough | PassEnd::Continue) => {
            Next::Condition
        }
        (_, PassEnd::Break) => Next::Exit,
        (_, PassEnd::Leave) => Next::Outside,
    }
}

/// Whether the walk joins a pass end's state into the state it reads the
/// loop's next part from (a `for`'s increment, a `do`'s condition, a
/// `while`'s condition and so its exit).
#[must_use]
pub fn rejoins_pass(kind: LoopKind, end: PassEnd) -> bool {
    matches!(next_part(kind, end), Next::Increment | Next::Condition)
}

/// Card **SOURCE-REVIEW-FOR-INCREMENT-PRECISION** (gateway rule 11rc): which
/// phase of a `for` statement's walk is reading the increment expression.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForIncrementPhase {
    /// Pre-body invalidation pass from the condition-test state: computes
    /// guard/status/refinement invalidations for later passes without
    /// recording observations.
    PreBodyInvalidation,
    /// Post-body pass from the body's fall-through joined with every
    /// `continue` state: records observations.
    PostBodyJoined,
}

/// Whether the walk records observations when reading a `for` statement's
/// increment in `phase`.
#[must_use]
pub fn records_increment_observations(phase: ForIncrementPhase) -> bool {
    matches!(phase, ForIncrementPhase::PostBodyJoined)
}

/// Card **SOURCE-REVIEW-FOR-INCREMENT-PRECISION** (gateway rule 11rc): a
/// candidate state to join into a `for` statement's post-loop exit state.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ForExitSource {
    /// The state before the initializer ran (never joined: C11 §6.8.5.3
    /// executes the initializer before the first condition test).
    BeforeInit,
    /// The condition-test state (after the initializer and condition).
    ConditionTest,
    /// The joined states of `break` statements targeting this loop.
    BreakExit,
}

/// Whether a `for` statement's post-loop exit state joins `source`.
#[must_use]
pub fn joins_for_exit(source: ForExitSource) -> bool {
    matches!(
        source,
        ForExitSource::ConditionTest | ForExitSource::BreakExit
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::decision_vectors;

    fn kind(name: &str) -> LoopKind {
        match name {
            "forLoop" => LoopKind::For,
            "whileLoop" => LoopKind::While,
            "doLoop" => LoopKind::Do,
            other => panic!("unknown loop kind {other}"),
        }
    }

    fn end(name: &str) -> PassEnd {
        match name {
            "fallThrough" => PassEnd::FallThrough,
            "continued" => PassEnd::Continue,
            "broke" => PassEnd::Break,
            "left" => PassEnd::Leave,
            other => panic!("unknown pass end {other}"),
        }
    }

    fn next_name(next: Next) -> &'static str {
        match next {
            Next::Increment => "increment",
            Next::Condition => "condition",
            Next::Exit => "exit",
            Next::Outside => "outside",
        }
    }

    fn increment_phase(name: &str) -> ForIncrementPhase {
        match name {
            "preBodyInvalidation" => ForIncrementPhase::PreBodyInvalidation,
            "postBodyJoined" => ForIncrementPhase::PostBodyJoined,
            other => panic!("unknown increment phase {other}"),
        }
    }

    fn exit_source(name: &str) -> ForExitSource {
        match name {
            "beforeInit" => ForExitSource::BeforeInit,
            "conditionTest" => ForExitSource::ConditionTest,
            "breakExit" => ForExitSource::BreakExit,
            other => panic!("unknown exit source {other}"),
        }
    }

    /// `QCore.SourceReviewForIncrementOrder.nextPart`, `rejoinsPass`,
    /// `recordsIncrementObservations` and `joinsForExit`, bound through
    /// `tests/vectors/loop_walk_order.vectors.json`.
    #[test]
    fn decision_vectors_hold() {
        let vf = decision_vectors::VectorFile::from_json(include_str!(
            "../tests/vectors/loop_walk_order.vectors.json"
        ));
        let mut harness = vf.harness();
        let rows = harness.assert_table(
            "next_part",
            |row| next_name(next_part(kind(row.str("kind")), end(row.str("end")))),
            decision_vectors::VectorRow::expected_str,
        );
        assert_eq!(rows.len(), 12);
        let rows = harness.assert_table(
            "rejoins_pass",
            |row| rejoins_pass(kind(row.str("kind")), end(row.str("end"))),
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 12);
        let rows = harness.assert_table(
            "records_increment_observations",
            |row| records_increment_observations(increment_phase(row.str("phase"))),
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 2);
        let rows = harness.assert_table(
            "joins_for_exit",
            |row| joins_for_exit(exit_source(row.str("source"))),
            decision_vectors::VectorRow::expected_bool,
        );
        assert_eq!(rows.len(), 3);
        harness.finish();
    }

    #[test]
    fn continue_reaches_the_increment_and_break_skips_it() {
        assert_eq!(next_part(LoopKind::For, PassEnd::Continue), Next::Increment);
        assert_eq!(next_part(LoopKind::For, PassEnd::Break), Next::Exit);
        assert_eq!(next_part(LoopKind::Do, PassEnd::Continue), Next::Condition);
        assert!(!rejoins_pass(LoopKind::For, PassEnd::Break));
        assert!(!rejoins_pass(LoopKind::While, PassEnd::Leave));
        assert!(!records_increment_observations(
            ForIncrementPhase::PreBodyInvalidation
        ));
        assert!(records_increment_observations(
            ForIncrementPhase::PostBodyJoined
        ));
        assert!(!joins_for_exit(ForExitSource::BeforeInit));
        assert!(joins_for_exit(ForExitSource::ConditionTest));
        assert!(joins_for_exit(ForExitSource::BreakExit));
    }
}
