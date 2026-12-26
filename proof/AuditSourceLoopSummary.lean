-- SPDX-License-Identifier: Apache-2.0
--
-- Licensed under the Apache License, Version 2.0 (the "License");
-- you may not use this file except in compliance with the License.
-- You may obtain a copy of the License at
--
--     http://www.apache.org/licenses/LICENSE-2.0
--
-- Unless required by applicable law or agreed to in writing, software
-- distributed under the License is distributed on an "AS IS" BASIS,
-- WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
-- See the License for the specific language governing permissions and
-- limitations under the License.

import QCore.SourceLoopSummary
import QCore.Vectors.SourceLoopSummaryVectors

-- Card CONF-14 (`CONF-SOURCE-LOOP-BOUNDS`, review row R06):
-- `source.loop-summary.v1`, the source route into the loop-summary
-- vocabulary (`qcore_core::source_loop_summary`, the sequential route's
-- `[| #summarize |] for NAME in 0..BOUND { … }`).

-- The decision: a count establishes exactly `exact`, in range only.
#print axioms QCore.SourceLoopSummary.countDecision_exact_iff
#print axioms QCore.SourceLoopSummary.evidence_count_in_range
#print axioms QCore.SourceLoopSummary.evidence_count_out_of_range
#print axioms QCore.SourceLoopSummary.evidence_count_some_iff

-- `isize`/`usize` (card LOOP-SUMMARY-TARGET-WIDTH): the recorded target's
-- maximum, which differs between the two widths, and the table that binds it.
#print axioms QCore.SourceLoopSummary.parameterDecision_atMost_iff
#print axioms QCore.SourceLoopSummary.recorded_target_establishes_its_maximum
#print axioms QCore.SourceLoopSummary.width_maxima_differ
#print axioms QCore.SourceLoopSummary.target_width_nonzero_net_refused

-- The separation, from source: a count never establishes a maximum, a
-- parameter never establishes an exact count, nothing is unbounded.
#print axioms QCore.SourceLoopSummary.count_never_maximum
#print axioms QCore.SourceLoopSummary.parameter_never_exact
#print axioms QCore.SourceLoopSummary.source_never_unbounded

-- Fail-closed refusals.
#print axioms QCore.SourceLoopSummary.nonInteger_parameter_refused
#print axioms QCore.SourceLoopSummary.unrecorded_target_parameter_refused
#print axioms QCore.SourceLoopSummary.count_outside_range_refused

-- The R06 properties, transported from `ResearchExtensions` to the source
-- route: exact keeps `count * net`, a nonzero-net maximum is refused, an
-- admitted maximum has zero net and covers every count up to it.
#print axioms QCore.SourceLoopSummary.source_exact_retains_net
#print axioms QCore.SourceLoopSummary.source_nonzero_net_maximum_refused
#print axioms QCore.SourceLoopSummary.source_maximum_has_zero_net
#print axioms QCore.SourceLoopSummary.source_maximum_covers_every_count
#print axioms QCore.SourceLoopSummary.same_body_exact_admitted_maximum_refused

-- The Rust binding (`source_loop_summary.vectors.json`).
#print axioms QCore.Vectors.SourceLoopSummaryVectors.count_decision_vectors_hold
#print axioms QCore.Vectors.SourceLoopSummaryVectors.count_decision_vectors_count
#print axioms QCore.Vectors.SourceLoopSummaryVectors.parameter_decision_vectors_hold
#print axioms QCore.Vectors.SourceLoopSummaryVectors.parameter_decision_vectors_count
#print axioms QCore.Vectors.SourceLoopSummaryVectors.summary_outcome_vectors_hold
#print axioms QCore.Vectors.SourceLoopSummaryVectors.summary_outcome_vectors_count
