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

import QCore.ShiftMeasure

/-! Audited companion to W45-FB-MEASURE-SHIFT-PRECONDITION (right-shift loop measure with non-negativity precondition, gateway rule 44). -/

#print axioms QCore.ShiftMeasure.shift_bound_steps_one
#print axioms QCore.ShiftMeasure.pow_two_pos
#print axioms QCore.ShiftMeasure.shift_step_strictly_decreases
#print axioms QCore.ShiftMeasure.iterShift_eq_div
#print axioms QCore.ShiftMeasure.shift_terminates_in_bound
#print axioms QCore.ShiftMeasure.halving_terminates_in_width
#print axioms QCore.ShiftMeasure.width_le_mul_shiftBoundSteps
#print axioms QCore.ShiftMeasure.shift_terminates_in_div_ceil
#print axioms QCore.ShiftMeasure.shift_run_prefix
#print axioms QCore.ShiftMeasure.shift_run_bounded_by
#print axioms QCore.ShiftMeasure.shift_run_bounded
#print axioms QCore.ShiftMeasure.halving_run_bounded
#print axioms QCore.ShiftMeasure.shift_run_32_bounded
#print axioms QCore.ShiftMeasure.shift_run_64_bounded
#print axioms QCore.ShiftMeasure.no_iteration_when_zero
#print axioms QCore.ShiftMeasure.neg_one_arith_shift_fixed
#print axioms QCore.ShiftMeasure.neg_one_shift_never_terminates
#print axioms QCore.ShiftMeasure.zero_shift_never_terminates
#print axioms QCore.ShiftMeasure.written_shift_counter_never_exits
#print axioms QCore.ShiftMeasure.skipped_shift_never_exits
#print axioms QCore.ShiftMeasure.an_admitted_shift_shape_meets_the_premises
#print axioms QCore.ShiftMeasure.a_missing_nonneg_precondition_is_refused
#print axioms QCore.ShiftMeasure.a_body_write_to_shift_counter_is_refused
#print axioms QCore.ShiftMeasure.a_continue_before_shift_is_refused
#print axioms QCore.ShiftMeasure.an_out_of_range_shift_amount_is_refused
#print axioms QCore.ShiftMeasure.an_address_taken_shift_counter_is_refused
#print axioms QCore.ShiftMeasure.shift_decide_vectors_hold
