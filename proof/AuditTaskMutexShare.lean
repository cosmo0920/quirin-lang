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

import QCore.TaskMutexShare
import QCore.Vectors.TaskMutexShareVectors

-- Card CONF-10 (first slice of `MUTEX-SHARE-CROSS-TASK-BUFFER`): the task
-- route's `own<Buffer>` shared under a checked mutex, with the unedited
-- scoped-task ledger and the unedited mutex checker checking one composed
-- trace (`qcore_core::task_mutex_share`).

-- The mutex projection: positionwise, an append homomorphism, and a reach
-- projects to the mutex model's access of the Buffer's whole payload.
#print axioms QCore.TaskMutexShare.projectEvent_length_le_one
#print axioms QCore.TaskMutexShare.projectTrace_append
#print axioms QCore.TaskMutexShare.projectTrace_access

-- The card's reach theorem, transported from `MutexShareCross` along the
-- projection without editing the mutex model: any reach of a protected
-- Buffer, at any point of any admitted composed schedule, names a guard the
-- reaching task holds over the Buffer's protector.
#print axioms QCore.TaskMutexShare.aSharedBufferIsReachableOnlyThroughTheProtocol
#print axioms QCore.TaskMutexShare.anUnguardedReachOfAProtectedBufferIsNeverAdmitted

-- The three gates the Rust composition calls, each with its exact admission
-- condition, bound to Rust by `task_mutex_share.vectors.json`.
#print axioms QCore.TaskMutexShare.shareGate_admit_iff
#print axioms QCore.TaskMutexShare.reachGate_undeclared_iff
#print axioms QCore.TaskMutexShare.releaseGate_iff
#print axioms QCore.Vectors.TaskMutexShareVectors.share_gate_vectors_hold
#print axioms QCore.Vectors.TaskMutexShareVectors.reach_gate_vectors_hold
#print axioms QCore.Vectors.TaskMutexShareVectors.release_gate_vectors_hold
#print axioms QCore.Vectors.TaskMutexShareVectors.share_gate_vectors_count
#print axioms QCore.Vectors.TaskMutexShareVectors.reach_gate_vectors_count
#print axioms QCore.Vectors.TaskMutexShareVectors.release_gate_vectors_count

-- The composition rules on the step, each failing closed.
#print axioms QCore.TaskMutexShare.aSharedBufferIsNeverDropped
#print axioms QCore.TaskMutexShare.aSharingGenerationIsNeverDestroyed
#print axioms QCore.TaskMutexShare.anUndeclaredReachIsRefused
#print axioms QCore.TaskMutexShare.aShareNamingNoGenerationIsRefused

-- The custody theorem: along every admitted composed trace, every
-- outstanding share's Buffer is still in custody, whatever interleaving the
-- trace records.
#print axioms QCore.TaskMutexShare.kstep_preserves_pinned
#print axioms QCore.TaskMutexShare.theLenderKeepsCustodyWhileShared
#print axioms QCore.TaskMutexShare.theEmptyStateIsPinned
