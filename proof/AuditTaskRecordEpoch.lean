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

import QCore.TaskRecordEpoch

-- Card `W48-QR-TASK-RECORD-EPOCH`: record declarations, captures, and results
-- on the composed epoch route (`source.epoch.tasks.v1`).

-- Leaf-flattening conservation of retained-Buffer counts.
#print axioms QCore.TaskRecordEpoch.retained_buffers_conserved_by_flattening
#print axioms QCore.TaskRecordEpoch.scalar_record_retains_zero
#print axioms QCore.TaskRecordEpoch.owning_record_retains_positive

-- Flattened capture parity with `QCore.ScalarEpochTasks`.
#print axioms QCore.TaskRecordEpoch.record_captures_match_flattened_leaves
#print axioms QCore.TaskRecordEpoch.record_captures_are_type_blind

-- Fail-closed leaf disposal agreement.
#print axioms QCore.TaskRecordEpoch.disposal_refuses_moved_on_leaf
#print axioms QCore.TaskRecordEpoch.disposal_refuses_mixed_leaves
#print axioms QCore.TaskRecordEpoch.uniform_release_derives_released

-- Epoch peak, credit, and recovery soundness (and fail-closed refusals).
#print axioms QCore.TaskRecordEpoch.epoch_bounds_sound
#print axioms QCore.TaskRecordEpoch.fail_closed_insufficient_peak
#print axioms QCore.TaskRecordEpoch.fail_closed_insufficient_credit
#print axioms QCore.TaskRecordEpoch.fail_closed_zero_retained_for_owning_record
#print axioms QCore.TaskRecordEpoch.credit_recovery_bounded
#print axioms QCore.TaskRecordEpoch.admitted_creator_exit_abandons_no_record_credit
