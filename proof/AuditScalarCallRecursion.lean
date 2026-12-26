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

import QCore.ScalarCallRecursion
import QCore.Vectors.ScalarCallRecursionVectors
#print axioms QCore.ScalarCallRecursion.admitted_recursion_is_bounded
#print axioms QCore.ScalarCallRecursion.library_recursion_refused
#print axioms QCore.ScalarCallRecursion.incomplete_run_refused
#print axioms QCore.ScalarCallRecursion.unreached_recursion_refused
#print axioms QCore.ScalarCallRecursion.acyclic_decides_as_before
#print axioms QCore.ScalarCallRecursion.admitted_iff
#print axioms QCore.ScalarCallRecursion.charge_some_sound
#print axioms QCore.ScalarCallRecursion.charge_some_within_calls
#print axioms QCore.ScalarCallRecursion.charge_refuses_deep
#print axioms QCore.ScalarCallRecursion.charge_refuses_long
#print axioms QCore.ScalarCallRecursion.admitted_run_within_route_bounds
#print axioms QCore.ScalarCallRecursion.charge_completes
#print axioms QCore.ScalarCallRecursion.sumCalls_length
#print axioms QCore.ScalarCallRecursion.sumCalls_bounded
#print axioms QCore.ScalarCallRecursion.sumCalls_deepest
#print axioms QCore.ScalarCallRecursion.sum_62_admitted
#print axioms QCore.ScalarCallRecursion.sum_63_refused
#print axioms QCore.ScalarCallRecursion.closedCheck_sound
#print axioms QCore.ScalarCallRecursion.closed_along_paths
#print axioms QCore.ScalarCallRecursion.cycle_members_agree
#print axioms QCore.ScalarCallRecursion.self_call_closed
#print axioms QCore.ScalarCallRecursion.io_reaches_through_cycle
#print axioms QCore.ScalarCallRecursion.narrow_sound
#print axioms QCore.ScalarCallRecursion.non_decreasing_refused
#print axioms QCore.ScalarCallRecursion.unguarded_decrement_refused
#print axioms QCore.ScalarCallRecursion.framesOf_cons
#print axioms QCore.ScalarCallRecursion.measuredFrames_ne_zero
#print axioms QCore.ScalarCallRecursion.sites_cover
#print axioms QCore.ScalarCallRecursion.hull_bounds
#print axioms QCore.ScalarCallRecursion.measured_call
#print axioms QCore.ScalarCallRecursion.measured_depth
#print axioms QCore.ScalarCallRecursion.measured_terminates
#print axioms QCore.ScalarCallRecursion.other_argument_refused
#print axioms QCore.ScalarCallRecursion.capped_sum_frames
#print axioms QCore.ScalarCallRecursion.uncapped_sum_frames
#print axioms QCore.ScalarCallRecursion.guard_after_call_refused
#print axioms QCore.ScalarCallRecursion.guard_on_other_arm_refused
#print axioms QCore.ScalarCallRecursion.signed_divisor_guard_refused
#print axioms QCore.ScalarCallRecursion.unsigned_divisor_guard_measured
#print axioms QCore.ScalarCallRecursion.stack_within_weight
#print axioms QCore.ScalarCallRecursion.mutual_has_no_weight
#print axioms QCore.ScalarCallRecursion.unmeasured_decides_as_budget
#print axioms QCore.ScalarCallRecursion.budget_admission_kept
#print axioms QCore.ScalarCallRecursion.measure_never_rescues_a_run
#print axioms QCore.ScalarCallRecursion.measured_admission
#print axioms QCore.Vectors.ScalarCallRecursionVectors.recursion_decision_vectors_hold
#print axioms QCore.Vectors.ScalarCallRecursionVectors.recursion_decision_vectors_count
#print axioms QCore.Vectors.ScalarCallRecursionVectors.narrow_vectors_hold
#print axioms QCore.Vectors.ScalarCallRecursionVectors.narrow_vectors_count
#print axioms QCore.Vectors.ScalarCallRecursionVectors.measured_frames_vectors_hold
#print axioms QCore.Vectors.ScalarCallRecursionVectors.measured_frames_vectors_count
#print axioms QCore.Vectors.ScalarCallRecursionVectors.measured_decision_vectors_hold
#print axioms QCore.Vectors.ScalarCallRecursionVectors.measured_decision_vectors_count
