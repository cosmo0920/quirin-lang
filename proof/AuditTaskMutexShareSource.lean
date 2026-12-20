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

import QCore.TaskMutexShareSource

-- Card CONF-12 (`MUTEX-SHARE-CROSS-TASK-BUFFER-SOURCE`): the task route's
-- `own<Buffer>` shared under a checked mutex from source
-- (`qcore_frontend::source_task_mutex`), every CFG path lowered to one
-- composed trace checked by `check_task_mutex_share`.

-- The judgment's row and the proof leg: the capture is admitted exactly into
-- a mutex share, and every reach of the shared Buffer along any admitted
-- composed schedule names a guard its own task holds.
#print axioms QCore.TaskMutexShareSource.theTaskBufferCrossesOnlyIntoAMutexShare
#print axioms QCore.TaskMutexShareSource.aTaskBufferShareIsReachableOnlyThroughTheProtocol

-- The path plan: the normal exit and every fallible site's failure edge, each
-- under both child placements, and admission is the conjunction over them.
#print axioms QCore.TaskMutexShareSource.pathsCount
#print axioms QCore.TaskMutexShareSource.everyCfgPathIsChecked
#print axioms QCore.TaskMutexShareSource.anAdmittedModuleAdmitsEveryPath

-- The failure edge's release: joins first clear every outstanding share, so
-- the release gate admits every destruction and drop that follows; released
-- first, the destruction is refused by rule 3.
#print axioms QCore.TaskMutexShareSource.krun_joins
#print axioms QCore.TaskMutexShareSource.theFailureCleanupPassesTheReleaseGate
#print axioms QCore.TaskMutexShareSource.releasingBeforeJoiningIsRefused
#print axioms QCore.TaskMutexShareSource.theReleaseJoinsFirst

-- CT46's composed shape on the task route: the lowered normal-path trace of
-- `compiler/tests/fixtures/task_mutex_share/ct46_task_buffer.qr`, bound by
-- `compiler/tests/ct46_task_buffer_composed_leg.rs`, admitted by the custody
-- kernel, every reach guarded, the share declared under its own generation.
#print axioms QCore.TaskMutexShareSource.ct46TaskBufferKernelAdmits
#print axioms QCore.TaskMutexShareSource.ct46TaskBufferEveryReachIsGuarded
#print axioms QCore.TaskMutexShareSource.ct46TaskBufferCrossesUnderItsGeneration
#print axioms QCore.TaskMutexShareSource.ct46TaskBufferLenderKeptCustody
