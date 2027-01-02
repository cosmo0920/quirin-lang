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

import QCore.W45FbBacklogPublicationBlocked

/-! Audited companion to `W45-FB-BACKLOG-PUBLICATION-BLOCKED`. -/

-- Verdict lattice helpers.
#print axioms QCore.W45FbBacklogPublicationBlocked.joinStatus_safe_left
#print axioms QCore.W45FbBacklogPublicationBlocked.joinStatus_safe_right
#print axioms QCore.W45FbBacklogPublicationBlocked.joinStatus_unknown_never_safe
#print axioms QCore.W45FbBacklogPublicationBlocked.joinStatus_unsafe_absorbs_right
#print axioms QCore.W45FbBacklogPublicationBlocked.joinStatus_unsafe_absorbs_left

-- OB-1 queue-uniqueness invariant.
#print axioms QCore.W45FbBacklogPublicationBlocked.backlogStep_preserves_queueInvariant
#print axioms QCore.W45FbBacklogPublicationBlocked.runBacklog_preserves_queueInvariant
#print axioms QCore.W45FbBacklogPublicationBlocked.reachable_ok_satisfies_ob1_uniqueness

-- Single-queue publication, double-publication refusal, and release-after-publication.
#print axioms QCore.W45FbBacklogPublicationBlocked.single_queue_publication_safe
#print axioms QCore.W45FbBacklogPublicationBlocked.single_queue_publication_records_one_queue
#print axioms QCore.W45FbBacklogPublicationBlocked.publish_unpublish_republish_safe
#print axioms QCore.W45FbBacklogPublicationBlocked.double_publication_refused
#print axioms QCore.W45FbBacklogPublicationBlocked.double_publication_never_safe
#print axioms QCore.W45FbBacklogPublicationBlocked.publish_other_container_refused
#print axioms QCore.W45FbBacklogPublicationBlocked.release_after_publication_unsafe
#print axioms QCore.W45FbBacklogPublicationBlocked.release_after_publication_never_safe

-- Indirect-access fail-closed preservation.
#print axioms QCore.W45FbBacklogPublicationBlocked.unmodeled_step_monotone
#print axioms QCore.W45FbBacklogPublicationBlocked.unmodeled_run_monotone
#print axioms QCore.W45FbBacklogPublicationBlocked.indirect_counter_access_never_safe
#print axioms QCore.W45FbBacklogPublicationBlocked.backlog_append_indirect_before_publish_unknown
#print axioms QCore.W45FbBacklogPublicationBlocked.backlog_append_indirect_after_publish_unknown

-- Concrete conformance witness.
#print axioms QCore.W45FbBacklogPublicationBlocked.concrete_w45_fb_backlog_publication_blocked_witness
