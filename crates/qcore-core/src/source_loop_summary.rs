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

//! `source.loop-summary.v1`: the source route into the loop-summary vocabulary
//! (card `CONF-14`, tracker `CONF-SOURCE-LOOP-BOUNDS`, review row `R06`).
//!
//! # What this module decides
//!
//! Which [`LoopBoundEvidence`] a source loop's bound establishes, and nothing
//! else. The summary itself is the unedited model's:
//! [`summarize_source_loop`] hands the body's flow and that evidence to
//! [`summarize_general_loop`] and reports what it returns.
//!
//! The bound is one of two things, and each establishes exactly one kind of
//! evidence:
//!
//! * **a check-time count** — a literal or a constant binding — establishes
//!   [`LoopBoundEvidence::Exact`]. The loop has no early exit (the admitting
//!   route refuses every exit form in a body), so it runs exactly that many
//!   times, which is the premise spec §L10's loop-summary rule 1 requires
//!   before `F^n` may be produced.
//! * **a function parameter of an integer type** — a value the checker does not
//!   know — establishes [`LoopBoundEvidence::AtMost`] with the type's maximum.
//!   The maximum of `isize` and `usize` is the builder's recorded target's
//!   (card `LOOP-SUMMARY-TARGET-WIDTH`); with no recorded target such a
//!   parameter establishes nothing. `for i in 0..n` runs `max(0, n)` times,
//!   which is at most the type's maximum, and may be zero. The parameter's value is never read
//!   as a count: an exact count is never derived from a non-constant bound.
//!
//! That is what makes the model's separation reachable from source. An
//! `Exact` summary keeps the body's net change times the count; an `AtMost`
//! summary of a body with nonzero net change is refused by the model
//! ([`LoopSummaryError::NonExactCustody`]), because one exact-net flow cannot
//! describe both zero and one iteration.
//!
//! # What it does not decide
//!
//! Allocation identity. The summary is the scalar flow projection; identity
//! custody is checked by the admitting route's own ownership model (spec
//! §L10, loop-summary rule 1: numeric flow checking must be paired with
//! identity custody checking). `QCore.SourceLoopSummary` states the decision and its theorems.

use crate::resource_accounting::{
    LoopBoundEvidence, LoopSummaryCertificate, LoopSummaryError, summarize_general_loop,
};
use crate::resource_flow::Flow;
use crate::scalar_types::{RecordedTarget, ScalarType, WidthError};

/// The largest exact count the construct admits. Equal to `source.loop.v1`'s
/// ceiling: an exact loop's identity models are checked once per iteration, so
/// the count is a cost the checker pays and is bounded rather than paid.
pub const MAX_EXACT_COUNT: u64 = crate::source_loop::MAX_ITERATIONS as u64;

/// What a source loop's bound is, as the admitting route read it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SummaryBound {
    /// A check-time count: a literal or a constant binding's value.
    Count(i128),
    /// A function parameter of this declared type, whose value the checker
    /// does not know.
    Parameter(ScalarType),
}

/// Why a bound establishes no evidence.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SummaryBoundRefusal {
    /// A count below zero.
    Negative { value: i128 },
    /// A count of zero: the body would never run, so it would never be
    /// checked against the iteration it describes.
    Zero,
    /// A count above [`MAX_EXACT_COUNT`].
    TooLarge { value: i128 },
    /// A parameter of a type that is not an integer (`bool`, `f32`, `f64`).
    NotAnInteger { ty: ScalarType },
    /// An `isize`/`usize` parameter with no recorded target: only that record
    /// states its maximum, so it is refused rather than guessed.
    TargetWidth { ty: ScalarType },
}

impl std::fmt::Display for SummaryBoundRefusal {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Negative { value } => write!(
                f,
                "{value} is not a count `source.loop-summary.v1` summarizes; a counted loop runs \
                 0..BOUND for a positive BOUND"
            ),
            Self::Zero => f.write_str(
                "a count of 0 runs no iteration, so this body would never be checked; \
                 `source.loop-summary.v1` refuses it rather than summarizing an unchecked body",
            ),
            Self::TooLarge { value } => write!(
                f,
                "{value} is above the {MAX_EXACT_COUNT} iterations an exact \
                 `source.loop-summary.v1` loop checks; the count is refused rather than truncated"
            ),
            Self::NotAnInteger { ty } => write!(
                f,
                "a `{ty}` parameter counts nothing; a summarized loop's parameter bound is an \
                 integer"
            ),
            Self::TargetWidth { ty } => write!(
                f,
                "a `{ty}` parameter's maximum depends on the target's width, and no recorded \
                 target was supplied, so the loop's maximum count is refused rather than guessed \
                 (supply one with `--recorded-target FILE`)"
            ),
        }
    }
}

/// Why a source loop has no summary.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SourceLoopSummaryRefusal {
    /// The bound establishes no evidence (`Q098`).
    Bound(SummaryBoundRefusal),
    /// The unedited model refused the evidence for this body (`Q200`).
    Model(LoopSummaryError),
}

/// The evidence a bound establishes, or why it establishes none.
///
/// Total, and the Rust twin of `QCore.SourceLoopSummary.evidence`: a count
/// yields only `Exact`, a parameter only `AtMost`, and nothing yields
/// `Terminating`, `Widened` or `Unbounded`. `target` is read for an `isize` or
/// `usize` parameter only.
pub fn summary_evidence(
    bound: SummaryBound,
    target: Option<&RecordedTarget>,
) -> Result<LoopBoundEvidence, SummaryBoundRefusal> {
    match bound {
        SummaryBound::Count(value) => {
            if value < 0 {
                Err(SummaryBoundRefusal::Negative { value })
            } else if value == 0 {
                Err(SummaryBoundRefusal::Zero)
            } else if value > i128::from(MAX_EXACT_COUNT) {
                Err(SummaryBoundRefusal::TooLarge { value })
            } else {
                Ok(LoopBoundEvidence::Exact(
                    u64::try_from(value).expect("the count is inside 1..=MAX_EXACT_COUNT"),
                ))
            }
        }
        SummaryBound::Parameter(ty) => {
            // `range` admits `bool` as `0..=1`, which counts nothing.
            if !ty.is_integer() {
                return Err(SummaryBoundRefusal::NotAnInteger { ty });
            }
            let (_, maximum) = ty.range(target).map_err(|error| match error {
                WidthError::NotAnInteger => SummaryBoundRefusal::NotAnInteger { ty },
                WidthError::NoRecordedTarget | WidthError::UnknownDataModel => {
                    SummaryBoundRefusal::TargetWidth { ty }
                }
            })?;
            // Every integer type's maximum is positive and fits `u64`: a
            // recorded target is 32 or 64 bits wide.
            Ok(LoopBoundEvidence::AtMost(
                u64::try_from(maximum).expect("an integer type's maximum fits u64"),
            ))
        }
    }
}

/// Summarize one source loop: the bound's evidence, then the unedited model.
pub fn summarize_source_loop(
    body: &Flow,
    bound: SummaryBound,
    target: Option<&RecordedTarget>,
) -> Result<LoopSummaryCertificate, SourceLoopSummaryRefusal> {
    let evidence = summary_evidence(bound, target).map_err(SourceLoopSummaryRefusal::Bound)?;
    summarize_general_loop(body, evidence).map_err(SourceLoopSummaryRefusal::Model)
}

#[cfg(test)]
#[path = "../tests/unit/source_loop_summary.rs"]
mod tests;
