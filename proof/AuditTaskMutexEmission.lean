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

import QCore.TaskMutexEmission

-- Card MUTEX-SHARE-CROSS-TASK-BUFFER-ROUTE: the C rendering of
-- `source.task-mutex.v1` (`qcore_core::task_mutex_c_emit`), modelled as its
-- shape gate and its control flow. Not a refinement theorem about C.

-- The rendered shape: a child's body is contiguous, so the creator performs
-- nothing while the child runs.
#print axioms QCore.TaskMutexEmission.aRunningChildIsAlone

-- The control flow: every run, whatever fails, is one checked trace.
#print axioms QCore.TaskMutexEmission.everyExecutionIsACheckedTrace
#print axioms QCore.TaskMutexEmission.theUnfailedExecutionIsTheNormalTrace
#print axioms QCore.TaskMutexEmission.everyExecutionIsKernelAdmitted

-- CT46's composed shape on the task route.
#print axioms QCore.TaskMutexEmission.ct46HasTheRenderedShape
#print axioms QCore.TaskMutexEmission.ct46EveryExecutionIsKernelAdmitted

-- Source-spelled write values (card TASK-MUTEX-CONCURRENT-EMISSION-REACH).
#print axioms QCore.TaskMutexEmission.releaseEventNotWrite
#print axioms QCore.TaskMutexEmission.failureWriteMatchesNormal
#print axioms QCore.TaskMutexEmission.writeValueUsesExplicit
#print axioms QCore.TaskMutexEmission.writeValueFallsBackToFill
#print axioms QCore.TaskMutexEmission.writesOkRefusesNonWrite
