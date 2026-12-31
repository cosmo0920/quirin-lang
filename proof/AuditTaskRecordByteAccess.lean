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

import QCore.TaskRecordByteAccess

-- Card `W48-QR-TASK-RECORD-BYTE-ACCESS`: byte access and error payloads
-- through a record field on the scoped-task route.

-- Leaf-path resolution is fail-closed.
#print axioms QCore.TaskRecordByteAccess.resolveLeaf_refuses_moved
#print axioms QCore.TaskRecordByteAccess.resolveLeaf_refuses_unsettled
#print axioms QCore.TaskRecordByteAccess.resolveLeaf_refuses_empty_path
#print axioms QCore.TaskRecordByteAccess.resolveLeaf_refuses_missing_or_subrecord
#print axioms QCore.TaskRecordByteAccess.resolveLeaf_some_implies_live_and_mem

-- Owner's byte read through a record field: soundness and fail-closed refusals.
#print axioms QCore.TaskRecordByteAccess.fieldByteRead_admitted_implies_valid_owner_read
#print axioms QCore.TaskRecordByteAccess.fieldByteRead_refuses_moved_record
#print axioms QCore.TaskRecordByteAccess.fieldByteRead_refuses_hole_or_dropped_leaf
#print axioms QCore.TaskRecordByteAccess.fieldByteRead_refuses_non_buffer_leaf
#print axioms QCore.TaskRecordByteAccess.fieldByteRead_refuses_lent_leaf
#print axioms QCore.TaskRecordByteAccess.fieldByteRead_refuses_out_of_range_index

-- Error payload raise through a record field: custody conservation and refusals.
#print axioms QCore.TaskRecordByteAccess.fieldRaisePayload_transfers_exact_leaf
#print axioms QCore.TaskRecordByteAccess.fieldRaisePayload_roundtrip_conserves_custody
#print axioms QCore.TaskRecordByteAccess.fieldRaisePayload_refuses_moved_record
#print axioms QCore.TaskRecordByteAccess.fieldRaisePayload_refuses_hole_or_dropped_leaf
#print axioms QCore.TaskRecordByteAccess.fieldRaisePayload_refuses_non_buffer_leaf
#print axioms QCore.TaskRecordByteAccess.fieldRaisePayload_refuses_typed_buffer_mismatch
#print axioms QCore.TaskRecordByteAccess.fieldRaisePayload_refuses_lent_or_shared_leaf
#print axioms QCore.TaskRecordByteAccess.fieldRaisePayload_refuses_leaked_sibling_leaf

-- Non-vacuity witness for nested record byte read and error payload raise.
#print axioms QCore.TaskRecordByteAccess.nested_record_byte_read_and_raise_non_vacuous
