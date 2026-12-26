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

import QCore.TaskMutexInterleaving

-- Card MUTEX-SHARE-CROSS-TASK-BUFFER-CONCURRENT-EMISSION: the interleavings
-- `qcore_core::task_mutex_interleaving` checks before it emits
-- `source.task-mutex.v1`'s program without the turn protocol. A statement
-- about event orders, not a refinement theorem about C.

-- The enumeration is exactly the interleavings.
#print axioms QCore.TaskMutexInterleaving.explored_iff_runs
#print axioms QCore.TaskMutexInterleaving.everyInterleavingIsExplored
#print axioms QCore.TaskMutexInterleaving.everyExploredOrderIsAnInterleaving

-- So a check of the enumeration is a check of every interleaving.
#print axioms QCore.TaskMutexInterleaving.everyInterleavingIsAdmitted
#print axioms QCore.TaskMutexInterleaving.aReachablePointIsNotStuck
#print axioms QCore.TaskMutexInterleaving.acquisitionsAreSeparatedByARelease

-- CT46: its orders, their admission by both kernels, and its contention.
#print axioms QCore.TaskMutexInterleaving.ct46InterleavingOrders
#print axioms QCore.TaskMutexInterleaving.ct46EveryInterleavingIsAdmitted
#print axioms QCore.TaskMutexInterleaving.ct46IsNeverStuck
#print axioms QCore.TaskMutexInterleaving.ct46TasksContend
