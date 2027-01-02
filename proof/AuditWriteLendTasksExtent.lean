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

import QCore.WriteLendTasksExtent

/-! Audited parity for card `WRITE-LEND-TASKS-EXTENT`. -/

-- Definitions.
#print axioms QCore.WriteLendTasksExtent.BUFFER_PAYLOAD_BYTES
#print axioms QCore.WriteLendTasksExtent.inExtent
#print axioms QCore.WriteLendTasksExtent.inBufferExtent
#print axioms QCore.WriteLendTasksExtent.admitsExtentLease
#print axioms QCore.WriteLendTasksExtent.openExtentLease
#print axioms QCore.WriteLendTasksExtent.admitsTaskRecordField

-- Extent characterization and fail-closed refusals.
#print axioms QCore.WriteLendTasksExtent.inExtent_iff
#print axioms QCore.WriteLendTasksExtent.inExtent_implies_every_byte_within_extent
#print axioms QCore.WriteLendTasksExtent.out_of_extent_refused
#print axioms QCore.WriteLendTasksExtent.buffer_out_of_extent_refused
#print axioms QCore.WriteLendTasksExtent.open_out_of_extent_refused
#print axioms QCore.WriteLendTasksExtent.empty_or_inverted_range_refused
#print axioms QCore.WriteLendTasksExtent.overlapping_range_refused
#print axioms QCore.WriteLendTasksExtent.third_writer_refused

-- Reachability invariants: extent containment, rebasing, and write exclusivity.
#print axioms QCore.WriteLendTasksExtent.extent_reachable_implies_reachable
#print axioms QCore.WriteLendTasksExtent.extent_reachable_all_within_extent
#print axioms QCore.WriteLendTasksExtent.admitted_write_within_extent
#print axioms QCore.WriteLendTasksExtent.rebased_write_within_extent
#print axioms QCore.WriteLendTasksExtent.extent_write_exclusivity

-- Task-record `bytes` field refusal (`W48-QR-TASK-RECORD-CAPTURES`).
#print axioms QCore.WriteLendTasksExtent.bytes_field_refused_in_task_record
#print axioms QCore.WriteLendTasksExtent.owned_buffer_field_admitted_in_task_record

-- Concrete `[0, 4)` split witnesses and non-vacuity contrast.
#print axioms QCore.WriteLendTasksExtent.split_halves_disjoint
#print axioms QCore.WriteLendTasksExtent.split_halves_in_buffer_extent
#print axioms QCore.WriteLendTasksExtent.split_halves_reachable
#print axioms QCore.WriteLendTasksExtent.buffer_extent_positive_vs_negative_contrast
