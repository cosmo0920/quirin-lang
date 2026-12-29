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

import QCore.SourceLoopEmission
import QCore.Vectors.SourceLoopEmissionVectors

-- Card LOOP-SUMMARY-EMISSION (review row R06): the argument-passing call and
-- the emitted loop of `source.loop-summary.v1` (`qcore_core::bounded_call`).
-- A model of the loop, not a refinement of the emitted C.

-- The counter: exact count, no overflow, the maximum, and why `<` not `≤`.
#print axioms QCore.SourceLoopEmission.emitted_loop_runs_exact_count
#print axioms QCore.SourceLoopEmission.emitted_loop_never_overflows
#print axioms QCore.SourceLoopEmission.emitted_loop_at_maximum
#print axioms QCore.SourceLoopEmission.nonpositive_bound_runs_nothing
#print axioms QCore.SourceLoopEmission.inclusive_loop_overflows_at_maximum

-- The argument: admitted exactly in range, and its count is covered.
#print axioms QCore.SourceLoopEmission.argument_admitted_iff
#print axioms QCore.SourceLoopEmission.argument_above_maximum_refused
#print axioms QCore.SourceLoopEmission.argument_below_minimum_refused
#print axioms QCore.SourceLoopEmission.emitted_count_is_covered

-- `isize`/`usize` at the recorded width (card LOOP-SUMMARY-TARGET-WIDTH).
#print axioms QCore.SourceLoopEmission.width_maximum_is_type_maximum
#print axioms QCore.SourceLoopEmission.unrecorded_target_admits_no_argument
#print axioms QCore.SourceLoopEmission.emitted_target_count_is_covered

-- Custody over every count.
#print axioms QCore.SourceLoopEmission.replay_append
#print axioms QCore.SourceLoopEmission.every_count_preserves_custody
#print axioms QCore.SourceLoopEmission.leaking_body_fails_at_second_iteration

-- A count forwarded through an acyclic chain of calls (cards
-- LOOP-SUMMARY-PARAMETER-FORWARDING and LOOP-SUMMARY-LONGER-CALL-CHAIN): the
-- type rule, transitivity, the composed count and the composed trace.
#print axioms QCore.SourceLoopEmission.forwarded_argument_is_held
#print axioms QCore.SourceLoopEmission.forward_admitted_iff
#print axioms QCore.SourceLoopEmission.forward_admitted_trans
#print axioms QCore.SourceLoopEmission.lossy_forward_refused
#print axioms QCore.SourceLoopEmission.unrecorded_target_forwards_nothing
#print axioms QCore.SourceLoopEmission.wrapped_forward_changes_the_count
#print axioms QCore.SourceLoopEmission.forwarded_count_is_covered
#print axioms QCore.SourceLoopEmission.substitute_eval
#print axioms QCore.SourceLoopEmission.forwarded_call_is_inlined
#print axioms QCore.SourceLoopEmission.forwarded_trace
#print axioms QCore.SourceLoopEmission.nested_forwarded_trace
#print axioms QCore.SourceLoopEmission.forwarded_call_preserves_custody
#print axioms QCore.SourceLoopEmission.forwardedCount_eq

-- A parameter-bounded loop in a branch arm (card LOOP-SUMMARY-ARM-EMISSION):
-- taken-arm runs/events/trace, untaken-arm silence, custody join, and joined
-- summary coverage.
#print axioms QCore.SourceLoopEmission.runsEventCount_append
#print axioms QCore.SourceLoopEmission.runsEventCount_eq_trace_length
#print axioms QCore.SourceLoopEmission.branch_runs_taken_arm
#print axioms QCore.SourceLoopEmission.branch_event_count_is_taken_arm
#print axioms QCore.SourceLoopEmission.branch_trace_is_taken_arm
#print axioms QCore.SourceLoopEmission.branch_untaken_arm_runs_nothing
#print axioms QCore.SourceLoopEmission.branch_preserves_custody
#print axioms QCore.SourceLoopEmission.branch_loop_count_is_covered

-- The Rust binding (`source_loop_emission.vectors.json`).
#print axioms QCore.Vectors.SourceLoopEmissionVectors.argument_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopEmissionVectors.argument_admitted_vectors_count
#print axioms QCore.Vectors.SourceLoopEmissionVectors.target_argument_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopEmissionVectors.target_argument_admitted_vectors_count
#print axioms QCore.Vectors.SourceLoopEmissionVectors.iterations_vectors_hold
#print axioms QCore.Vectors.SourceLoopEmissionVectors.iterations_vectors_count
#print axioms QCore.Vectors.SourceLoopEmissionVectors.forward_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopEmissionVectors.forward_admitted_vectors_count
#print axioms QCore.Vectors.SourceLoopEmissionVectors.target_forward_admitted_vectors_hold
#print axioms QCore.Vectors.SourceLoopEmissionVectors.target_forward_admitted_vectors_count
#print axioms QCore.Vectors.SourceLoopEmissionVectors.forwarded_count_vectors_hold
#print axioms QCore.Vectors.SourceLoopEmissionVectors.forwarded_count_vectors_count
