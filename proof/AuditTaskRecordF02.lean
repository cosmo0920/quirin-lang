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

import QCore.TaskRecordF02

-- Card `W48-QR-TASK-RECORD-F02`: the F02 observable alphabet grown by
-- `ObservedOutcome::Record`.

-- Wire-format round-trip and single-event collapse (N leaves -> 1 Completed event).
#print axioms QCore.TaskRecordF02.render_parse_roundtrip
#print axioms QCore.TaskRecordF02.record_completion_parses_to_single_event

-- Fail-closed refusals on malformed/truncated/mismatched RECORD streams.
#print axioms QCore.TaskRecordF02.truncated_record_refused
#print axioms QCore.TaskRecordF02.mismatched_task_leaf_refused
#print axioms QCore.TaskRecordF02.nested_record_leaf_refused

-- Conservativity: non-record traces relate identically to TaskTraceWrites.relate.
#print axioms QCore.TaskRecordF02.embed_injective
#print axioms QCore.TaskRecordF02.rcheckOrder_embed
#print axioms QCore.TaskRecordF02.record_free_traces_relate_exactly_as_before

-- Non-vacuity in both directions (including multi-buffer R4/R5 enforcement).
#print axioms QCore.TaskRecordF02.scalar_record_run_is_admitted
#print axioms QCore.TaskRecordF02.multi_buffer_record_run_is_admitted
#print axioms QCore.TaskRecordF02.mutated_record_leaf_is_refused
#print axioms QCore.TaskRecordF02.unallocated_record_buffer_leaf_is_refused
#print axioms QCore.TaskRecordF02.early_release_of_second_record_buffer_is_refused
