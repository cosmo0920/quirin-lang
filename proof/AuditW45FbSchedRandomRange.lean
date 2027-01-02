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

import QCore.W45FbSchedRandomRange

/-! Audited companion to `W45-FB-SCHED-RANDOM-RANGE`. -/

-- Verdict lattice helpers.
#print axioms QCore.W45FbSchedRandomRange.joinStatus_safe_left
#print axioms QCore.W45FbSchedRandomRange.joinStatus_safe_right
#print axioms QCore.W45FbSchedRandomRange.joinStatus_unknown_never_safe
#print axioms QCore.W45FbSchedRandomRange.joinStatus_unknown_left_never_safe
#print axioms QCore.W45FbSchedRandomRange.joinStatus_unsafe_absorbs_right
#print axioms QCore.W45FbSchedRandomRange.joinStatus_unsafe_absorbs_left

-- Range precondition and rejection-limit non-degeneracy.
#print axioms QCore.W45FbSchedRandomRange.rejectionLimit_eq_copies_mul
#print axioms QCore.W45FbSchedRandomRange.rejectionLimit_le_randMax
#print axioms QCore.W45FbSchedRandomRange.rejectionLimit_mod_eq_zero
#print axioms QCore.W45FbSchedRandomRange.precond_ok_iff
#print axioms QCore.W45FbSchedRandomRange.precond_ok_limit_ge_range
#print axioms QCore.W45FbSchedRandomRange.precond_ok_limit_pos
#print axioms QCore.W45FbSchedRandomRange.precond_ok_acceptance_at_least_half
#print axioms QCore.W45FbSchedRandomRange.precond_ok_has_exiting_draw
#print axioms QCore.W45FbSchedRandomRange.range_zero_div_by_zero
#print axioms QCore.W45FbSchedRandomRange.cap_below_base_gives_range_zero
#print axioms QCore.W45FbSchedRandomRange.cap_below_base_div_by_zero
#print axioms QCore.W45FbSchedRandomRange.range_gt_randMax_degenerate

-- Rejection-loop non-termination under precondition failure / adversarial draws.
#print axioms QCore.W45FbSchedRandomRange.degenerate_limit_always_rejects
#print axioms QCore.W45FbSchedRandomRange.degenerate_limit_never_terminates
#print axioms QCore.W45FbSchedRandomRange.range_zero_never_ok
#print axioms QCore.W45FbSchedRandomRange.adversarial_draws_never_terminate

-- Fail-closed loop-measure refusal vs bounded counted-loop admission.
#print axioms QCore.W45FbSchedRandomRange.rejection_while_refused
#print axioms QCore.W45FbSchedRandomRange.rejection_for_no_increment_refused
#print axioms QCore.W45FbSchedRandomRange.rejection_for_no_bound_refused
#print axioms QCore.W45FbSchedRandomRange.bounded_counted_for_admitted
#print axioms QCore.W45FbSchedRandomRange.unbounded_rejection_loop_never_safe
#print axioms QCore.W45FbSchedRandomRange.invalid_range_never_safe
#print axioms QCore.W45FbSchedRandomRange.valid_range_and_bounded_loop_safe
#print axioms QCore.W45FbSchedRandomRange.bounded_loop_run_terminates_within_bound

-- Concrete conformance witness.
#print axioms QCore.W45FbSchedRandomRange.concrete_w45_fb_sched_random_range_witness
