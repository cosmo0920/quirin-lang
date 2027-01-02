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

import QCore.W45FbBacklogReferenceVocabulary

/-! Audited companion to `W45-FB-BACKLOG-REFERENCE-VOCABULARY`. -/

-- Verdict lattice.
#print axioms QCore.W45FbBacklogReferenceVocabulary.joinStatus_safe_left
#print axioms QCore.W45FbBacklogReferenceVocabulary.joinStatus_safe_right
#print axioms QCore.W45FbBacklogReferenceVocabulary.joinStatus_unknown_never_safe
#print axioms QCore.W45FbBacklogReferenceVocabulary.joinStatus_unknown_left_never_safe
#print axioms QCore.W45FbBacklogReferenceVocabulary.joinStatus_unsafe_absorbs_right
#print axioms QCore.W45FbBacklogReferenceVocabulary.joinStatus_comm

-- OB-2 & OB-3 wrapper-to-chunk reference conservation.
#print axioms QCore.W45FbBacklogReferenceVocabulary.refStep_preserves_ob2
#print axioms QCore.W45FbBacklogReferenceVocabulary.refStep_preserves_ob3
#print axioms QCore.W45FbBacklogReferenceVocabulary.runRef_preserves_ob2_and_ob3
#print axioms QCore.W45FbBacklogReferenceVocabulary.partial_fanout_close_triggers_ob2_violation
#print axioms QCore.W45FbBacklogReferenceVocabulary.duplicate_wrapper_same_queue_triggers_ob3_violation
#print axioms QCore.W45FbBacklogReferenceVocabulary.detach_then_close_succeeds

-- v1 vocabulary capability boundary.
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_all_backlog_targets_unknown
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_all_backlog_targets_never_safe
#print axioms QCore.W45FbBacklogReferenceVocabulary.relation_alone_all_slice_targets_unknown
#print axioms QCore.W45FbBacklogReferenceVocabulary.full_capabilities_discharge_all_targets

-- Gateway v1 enforcement boundary.
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_single_wrapper_carried_chunk_safe
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_release_holder_then_close_chunk_safe
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_second_wrapper_same_chunk_unknown
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_close_carried_chunk_unsafe
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_close_untracked_element_chunk_unknown
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_close_held_chunk_unknown
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_return_with_retaining_wrapper_unknown
#print axioms QCore.W45FbBacklogReferenceVocabulary.v1_negative_scenarios_never_safe

-- Concrete conformance witness.
#print axioms QCore.W45FbBacklogReferenceVocabulary.concrete_w45_fb_backlog_reference_vocabulary_witness
